//! Take over changed files while the game runs.
use crate::build::{Piece, Template, value_at};
use crate::file::Kind;
use crate::look::place_of;
use crate::spawn::{connect, fill, linked, nobody};
use crate::{Origin, Scenes, is_warning};
use agentengine_core::Fault;
use agentengine_reflect::{Change, Key, Reader, StateHash, Value};
use agentengine_world::{Entity, World};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Files with their new contents, by path. `None` for one that is gone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edits(pub(crate) BTreeMap<String, Option<Result<String, String>>>);

impl Edits {
    pub fn new() -> Self {
        Self::default()
    }
    /// The new contents of a file such as `scenes/level.toml`.
    pub fn write(mut self, path: impl Into<String>, text: impl Into<String>) -> Self {
        self.0.insert(path.into(), Some(Ok(text.into())));
        self
    }
    pub fn delete(mut self, path: impl Into<String>) -> Self {
        self.0.insert(path.into(), None);
        self
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}

/// What one `load` or `spawn` has made, as far as it lives.
struct Group {
    id: Entity,
    file: String,
    living: BTreeMap<String, Entity>,
}

fn groups(world: &World) -> Vec<Group> {
    let mut groups: BTreeMap<Entity, Group> = BTreeMap::new();
    for (entity, origin) in world.all::<Origin>() {
        let new = || Group { id: origin.group, file: origin.file.clone(), living: BTreeMap::new() };
        let group = groups.entry(origin.group).or_insert_with(new);
        // The entity that stands for a scene is none of its entities.
        if !origin.name.is_empty() || Kind::of(&origin.file) == Some(Kind::Prefab) {
            group.living.insert(origin.name.clone(), entity);
        }
    }
    groups.into_values().collect()
}

impl Scenes {
    /// Take over changed files, and change what lives in the world in the same way.
    ///
    /// Only what a **file** has changed is applied: an entity that has moved or lost health since
    /// it was loaded keeps that, unless the file now says another position or health. New entities
    /// appear, removed ones go, and those that the game has removed do not come back. If any file
    /// has a mistake, everything stays as it was, and all mistakes are returned. The list has only
    /// what was really changed, so it is empty after saving what [`to_text`](Self::to_text) gave.
    ///
    /// This changes the state without a command, as `set` does. So a recording that runs meanwhile
    /// is only true up to here, unless the list of changes is empty: then the state is untouched.
    pub fn reload(&mut self, world: &mut World, edits: &Edits) -> Result<Vec<Change>, Vec<Fault>> {
        let new = self.with(edits.0.clone());
        let mut faults = new.check(world.types());
        faults.retain(|fault| !is_warning(fault));
        if !faults.is_empty() {
            return Err(faults);
        }
        let mut changes = Vec::new();
        for group in groups(world) {
            let templates =
                (self.template_in(world.types(), &group.file, &[]), new.template_in(world.types(), &group.file, &[]));
            // Without a file there is nothing to compare with, so what lives goes on.
            let (Some(old), Some(new)) = templates else { continue };
            if !Arc::ptr_eq(&old, &new) {
                Update { world, group, old: &old, new: &new, freed: BTreeSet::new(), changes: &mut changes }.run();
            }
        }
        *self = new;
        Ok(changes)
    }
}

struct Update<'a> {
    world: &'a mut World,
    group: Group,
    old: &'a Template,
    new: &'a Template,
    /// Those that stay although what they were attached to goes.
    freed: BTreeSet<Entity>,
    changes: &'a mut Vec<Change>,
}

impl Update<'_> {
    fn alive(&self, name: &str) -> Option<Entity> {
        self.group.living.get(name).copied().filter(|entity| self.world.contains(*entity))
    }

    fn run(mut self) {
        let gone: Vec<_> = self.old.pieces.iter().filter(|piece| self.new.find(&piece.name).is_none()).collect();
        self.free(&gone);
        for piece in gone {
            if let Some(entity) = self.alive(&piece.name) {
                let path = self.world.label(entity);
                self.world.despawn(entity);
                self.changes.push(Change { path, before: describe(piece), after: Value::Null });
            }
        }
        let mut born = Vec::new();
        for piece in &self.new.pieces {
            if self.old.find(&piece.name).is_some() || self.alive(&piece.name).is_some() {
                continue;
            }
            // Without the entity around it there is no place for it.
            if piece.around.is_some_and(|at| self.alive(&self.new.pieces[at].name).is_none()) {
                continue;
            }
            let entity = self.world.spawn_unnamed();
            if Kind::of(&self.group.file) == Some(Kind::Scene) {
                self.world.rename(entity, &piece.name);
            } else if let Some(root) = self.world.name(self.group.id).map(str::to_owned) {
                self.world.rename(entity, &format!("{root}.{}", piece.name));
            }
            fill(self.world, entity, piece, &self.group.file, self.group.id);
            self.group.living.insert(piece.name.clone(), entity);
            self.changes.push(Change { path: self.world.label(entity), before: Value::Null, after: describe(piece) });
            born.push((piece, entity));
        }
        // Every entity exists now, so the names lead somewhere.
        let living: Vec<Option<Entity>> = self.new.pieces.iter().map(|piece| self.alive(&piece.name)).collect();
        for (piece, entity) in born {
            let done = connect(self.world, entity, piece, &|at| living[at]);
            debug_assert!(done.is_ok(), "{done:?}");
        }
        for piece in &self.new.pieces {
            if let (Some(old), Some(entity)) = (self.old.find(&piece.name), self.alive(&piece.name)) {
                self.update(entity, old, piece);
            }
        }
    }

    /// An entity goes with its parent, so take off those that the new file still has. `update` attaches them.
    fn free(&mut self, gone: &[&Piece]) {
        let gone: BTreeSet<Entity> = gone.iter().filter_map(|piece| self.alive(&piece.name)).collect();
        if gone.is_empty() {
            return;
        }
        let kept: Vec<Entity> = self.new.pieces.iter().filter_map(|piece| self.alive(&piece.name)).collect();
        for entity in kept {
            let mut above = std::iter::successors(self.world.parent(entity), |parent| self.world.parent(*parent));
            if above.any(|parent| gone.contains(&parent)) && self.world.attach(entity, None).is_ok() {
                self.freed.insert(entity);
            }
        }
    }

    fn update(&mut self, entity: Entity, old: &Piece, new: &Piece) {
        let (was, is) = (above(self.old, old), above(self.new, new));
        let freed = self.freed.contains(&entity);
        if was != is || freed {
            let parent = is.as_deref().and_then(|name| match self.new.find(name) {
                Some(piece) => self.alive(&piece.name),
                None => self.world.find(name),
            });
            // The game can have attached the parent to this one meanwhile. Then it stays.
            let other = self.world.parent(entity) != parent;
            if (other || (freed && was != is)) && self.world.attach(entity, parent).is_ok() {
                let path = format!("{}/parent", self.world.label(entity));
                self.changes.push(Change { path, before: was.into(), after: is.into() });
            }
        }
        for component in &old.components {
            let name = component.name();
            if new.get(name).is_none() && self.world.component(entity, name).is_some() {
                self.set(entity, name, &[], &Value::Null);
                let path = format!("{}/{name}", self.world.label(entity));
                self.changes.push(Change { path, before: named(self.old, old, name), after: Value::Null });
            }
        }
        for component in &new.components {
            let name = component.name();
            let path = format!("{}/{name}", self.world.label(entity));
            let Some(before) = old.get(name) else {
                let whole = self.resolved(self.new, new, name, &component.item().to_save());
                if self.world.component(entity, name).is_some_and(|now| now.to_save() == whole) {
                    continue;
                }
                self.world.put(entity, component);
                self.link(entity, new, name);
                self.changes.push(Change { path, before: Value::Null, after: named(self.new, new, name) });
                continue;
            };
            let linked = [old, new].iter().any(|piece| piece.links.iter().any(|link| link.component == name));
            // The hash is much faster than a comparison of texts, but it does not see where a name leads.
            if !linked && hash(before.item()) == hash(component.item()) {
                continue;
            }
            // The game has taken the component away. That is its decision.
            let Some(now) = self.world.component(entity, name).map(|now| now.to_save()) else { continue };
            // With the real entities, since the key of a map can be one of them.
            let (was, is) = (
                self.resolved(self.old, old, name, &before.item().to_save()),
                self.resolved(self.new, new, name, &component.item().to_save()),
            );
            let mut parts = Vec::new();
            compare(&was, &is, &mut Vec::new(), &mut parts);
            let (before, after) = (named(self.old, old, name), named(self.new, new, name));
            for part in parts {
                // The file says what is so already, for example because it was written from the world.
                // And nothing can be said of an entity that the game has removed.
                if value_at(&is, &part) == value_at(&now, &part) || part.contains(&nobody().to_string()) {
                    continue;
                }
                self.apply(entity, new, name, &part, &is);
                let told: Vec<String> = part.iter().map(|step| self.told(step)).collect();
                let path = told.iter().fold(path.clone(), |path, step| format!("{path}/{step}"));
                let at = |value: &Value| value_at(value, &told).cloned().unwrap_or_default();
                self.changes.push(Change { path, before: at(&before), after: at(&after) });
            }
        }
    }

    /// Set one part to what the file says. If the game has changed the value around it so much
    /// that the part does not exist any more, set that instead.
    fn apply(&mut self, entity: Entity, new: &Piece, name: &str, part: &[String], whole: &Value) {
        let Some(component) = new.get(name) else { return };
        let mut path = part;
        loop {
            let value = value_at(whole, path).cloned().unwrap_or_default();
            if self.set(entity, name, path, &value) {
                return;
            }
            let Some((_, shorter)) = path.split_last() else { break };
            path = shorter;
        }
        self.world.put(entity, component);
        self.link(entity, new, name);
    }

    fn set(&mut self, entity: Entity, name: &str, path: &[String], value: &Value) -> bool {
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let before = self.world.copy_component(entity, name);
        let mut reader = Reader::strict();
        self.world.set_component(entity, name, &path, value, &mut reader);
        let done = reader.problems().is_empty();
        if let Some(before) = before.filter(|_| !done) {
            self.world.put(entity, &before);
        }
        done
    }

    fn link(&mut self, entity: Entity, piece: &Piece, name: &str) {
        for link in piece.links.iter().filter(|link| link.component == name) {
            let value = self.resolved(self.new, piece, name, &link.value);
            self.set(entity, name, &link.path, &value);
        }
    }

    /// With real entities in place of names. One that this reload has removed is still the same one.
    fn resolved(&self, template: &Template, piece: &Piece, name: &str, value: &Value) -> Value {
        let of = |at: usize| self.group.living.get(&template.pieces[at].name).copied();
        piece
            .links
            .iter()
            .filter(|link| link.component == name)
            .fold(value.clone(), |value, link| linked(self.world, link, &value, &of))
    }

    /// The key of a map as [`named`] gives it.
    fn told(&self, step: &str) -> String {
        let Some(entity) = Entity::parse(step) else { return step.into() };
        let piece = self.group.living.iter().find(|(_, living)| **living == entity).map(|(name, _)| name.as_str());
        piece.or_else(|| self.world.name(entity)).map_or(step, |name| if name.is_empty() { "." } else { name }).into()
    }
}

fn hash(item: &dyn agentengine_reflect::Reflect) -> u64 {
    let mut hash = StateHash::new();
    item.hash_state(&mut hash);
    hash.finish()
}

/// The name of what an entity is attached to.
fn above(template: &Template, piece: &Piece) -> Option<String> {
    use crate::links::Target;
    match &piece.parent {
        Some((_, Target::Outside(name))) => Some(name.clone()),
        _ => piece.above().map(|at| template.pieces[at].name.clone()),
    }
}

/// A component as text, with the names of entities. It can be compared with that of another template.
pub(crate) fn named(template: &Template, piece: &Piece, name: &str) -> Value {
    use crate::links::{Target, replace_entities};
    let value = piece.get(name).map(|component| component.item().to_save()).unwrap_or_default();
    let targets = piece.links.iter().filter(|link| link.component == name).flat_map(|link| &link.targets);
    let targets: Vec<_> = targets.collect();
    if targets.is_empty() {
        return value;
    }
    replace_entities(&value, &|handle| {
        let (_, target) = targets.iter().find(|(known, _)| *known == handle)?;
        Some(match target {
            Target::Piece(at) if template.pieces[*at].name.is_empty() => ".".into(),
            Target::Piece(at) => template.pieces[*at].name.clone(),
            Target::Outside(name) => name.clone(),
        })
    })
}

/// The paths of the smallest parts that differ. A list of numbers is one part.
pub(crate) fn compare(before: &Value, after: &Value, path: &mut Vec<String>, parts: &mut Vec<Vec<String>>) {
    if before == after {
        return;
    }
    match (before, after) {
        (Value::Object(a), Value::Object(b)) => {
            // Another variant of an enum has one other key, and only makes sense as a whole.
            if a.len() == 1 && b.len() == 1 && a.keys().next() != b.keys().next() {
                return parts.push(path.clone());
            }
            let gone = a.keys().filter(|key| !b.contains_key(*key));
            for key in b.keys().chain(gone) {
                let none = Value::Null;
                path.push(key.clone());
                compare(a.get(key).unwrap_or(&none), b.get(key).unwrap_or(&none), path, parts);
                path.pop();
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() && !a.iter().all(Value::is_number) => {
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                path.push(i.to_string());
                compare(a, b, path, parts);
                path.pop();
            }
        }
        _ => parts.push(path.clone()),
    }
}

/// A whole entity in a few words, for the list of changes.
pub(crate) fn describe(piece: &Piece) -> Value {
    let mut text = piece.prefab.clone().unwrap_or_else(|| {
        let names = piece.components.iter().map(|c| c.name()).filter(|name| !crate::look::PLACES.contains(name));
        names.collect::<Vec<_>>().join(", ")
    });
    if let Some(place) = place_of(piece) {
        text += &format!(" at {place}");
    }
    text.trim().into()
}
