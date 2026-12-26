//! From living entities back to a file.
//!
//! The text that exists is kept, and only what differs from the world is changed in it. Every
//! value that is written is read again on the spot, so what cannot be said in a file is noticed.
use crate::build::{Piece, Template, join, placed, value_at};
use crate::file::{Kind, Node};
use crate::layers::{Layer, copy_number, layers, makes_copies};
use crate::links::{Target, express, for_each_entity, replace_entities, resolve, up};
use crate::place::{self, Place, Places};
use crate::spawn::loaded;
use crate::{Origin, Scenes};
use agentengine_core::{Color, Fault, Quat, Result};
use agentengine_reflect::{Component, Key, Map, Reader, Reflect, Value};
use agentengine_world::{AnyComponent, Entity, Transform, Transform2, World};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, TableLike};

/// A file that says what the world is like.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    /// Where it belongs, such as `scenes/level.toml`.
    pub path: String,
    pub text: String,
    /// What a file cannot say, so that it is not in the text.
    pub notes: Vec<String>,
}

impl fmt::Display for Written {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl Scenes {
    /// The file of a loaded scene, changed so that it gives what lives in the world now. Comments,
    /// order and everything that is still true stay. It has only what differs from the prefabs and
    /// the defaults, with short numbers that give exactly the same state again.
    ///
    /// Only entities of this scene are written: [`adopt`](crate::adopt) adds others. A new scene
    /// begins as an empty file. After saving, [`reload`](Self::reload) finds nothing to change.
    pub fn to_text(&self, world: &World, scene: &str) -> Result<Written> {
        let Some((_, group)) = loaded(world).into_iter().find(|(name, _)| name == scene) else {
            return Err(Fault::new(format!("the scene `{scene}` is not loaded")).fix("load it first"));
        };
        let path = Kind::Scene.path(scene);
        let own = world.all::<Origin>().filter(|(entity, origin)| origin.group == group && *entity != group);
        let living = own.map(|(entity, origin)| (origin.name.clone(), entity)).collect();
        let text = self.text(&path).unwrap_or_default();
        Writer::new(self, world, path, text, living)?.run()
    }

    /// The file of a prefab that gives an entity like this one, with everything attached to it.
    /// Where it is in the world is left out. If the entity was made from another prefab, the new
    /// one extends that. If it was made from this one, its file is changed.
    pub fn to_prefab(&self, world: &World, entity: Entity, name: &str) -> Result<Written> {
        if !world.contains(entity) {
            return Err(Fault::new("the entity is gone"));
        }
        let path = Kind::Prefab.path(name);
        let base = world.get::<Origin>(entity).and_then(|origin| origin.prefab.clone());
        let base = base.filter(|base| self.files.contains_key(&Kind::Prefab.path(base)));
        let text = match (&base, self.text(&path)) {
            (Some(base), Some(text)) if base == name => text.to_owned(),
            (_, Some(_)) => {
                let label = world.label(entity);
                return Err(Fault::new(format!("there is a {path} already, and `{label}` is not made from it"))
                    .fix("take another name, or delete that file first"));
            }
            (Some(base), None) => format!("extends = {}\n", toml_edit::Value::from(base.as_str())),
            (None, None) => String::new(),
        };
        let mut living: BTreeMap<String, Entity> = [(String::new(), entity)].into();
        let mut next = vec![(String::new(), entity)];
        while let Some((around, entity)) = next.pop() {
            for child in world.children(entity) {
                let origin = world.get::<Origin>(*child).map(|origin| origin.name.as_str());
                let called = origin.filter(|name| !name.is_empty()).or(world.name(*child)).unwrap_or("part");
                let own = called.rsplit('.').next().unwrap_or(called);
                let mut name = join(&around, own);
                let mut number = 2;
                while living.contains_key(&name) {
                    name = join(&around, &format!("{own}-{number}"));
                    number += 1;
                }
                living.insert(name.clone(), *child);
                next.push((name, *child));
            }
        }
        // The place belongs to this one entity, and not to all that are made from the prefab.
        let mut world = world.clone();
        let same = match &base {
            Some(base) => {
                let template = self.template(world.types(), &Kind::Prefab.path(base))?;
                (template.pieces[0].transform().copied(), template.pieces[0].transform2().copied())
            }
            None => (None, None),
        };
        if let Some(transform) = world.get_mut::<Transform>(entity) {
            let usual = same.0.unwrap_or_default();
            (transform.position, transform.rotation) = (usual.position, usual.rotation);
            if base.is_some() && same.0.is_none() && *transform == usual {
                world.remove::<Transform>(entity);
            }
        }
        if let Some(transform) = world.get_mut::<Transform2>(entity) {
            let usual = same.1.unwrap_or_default();
            (transform.position, transform.degrees) = (usual.position, usual.degrees);
            if base.is_some() && same.1.is_none() && *transform == usual {
                world.remove::<Transform2>(entity);
            }
        }
        Writer::new(self, &world, path, &text, living)?.run()
    }
}

pub(crate) struct Writer<'a> {
    /// The table that makes several copies is meant, and not a table for one of them.
    pub common: bool,
    /// Whatever a text says stays in it, also what would be the same without.
    pub keeps: bool,
    world: &'a World,
    path: String,
    /// By name in the file.
    living: BTreeMap<String, Entity>,
    names: BTreeMap<Entity, String>,
    doc: DocumentMut,
    /// With the text as it is so far.
    scenes: Scenes,
    needs: BTreeSet<String>,
    notes: Vec<String>,
}

/// What a file has to say about a component.
struct Says {
    /// `None` if it is the same without.
    body: Option<Value>,
    /// Paths for `remove`.
    remove: Vec<String>,
}

impl<'a> Writer<'a> {
    pub fn new(
        scenes: &Scenes,
        world: &'a World,
        path: String,
        text: &str,
        living: BTreeMap<String, Entity>,
    ) -> Result<Self> {
        let scenes = scenes.with([(path.clone(), Some(Ok(text.to_owned())))]);
        // With mistakes in it nobody knows what the file means.
        scenes.template(world.types(), &path)?;
        let doc = text.parse::<DocumentMut>().map_err(|e| Fault::new(e.message().to_owned()).at(&path, 0))?;
        let names = living.iter().map(|(name, entity)| (*entity, name.clone())).collect();
        Ok(Self {
            common: false,
            keeps: false,
            world,
            path,
            living,
            names,
            doc,
            scenes,
            needs: BTreeSet::new(),
            notes: Vec::new(),
        })
    }

    fn template(&self) -> Result<std::sync::Arc<Template>> {
        self.scenes.template_in(self.world.types(), &self.path, &[]).ok_or_else(|| {
            let faults = self.scenes.files.get(&self.path).map(|file| file.faults.clone()).unwrap_or_default();
            crate::one(faults)
        })
    }
    /// Read the text again after the document has changed.
    fn renew(&mut self) -> Result<std::sync::Arc<Template>> {
        self.scenes = self.scenes.with([(self.path.clone(), Some(Ok(self.doc.to_string())))]);
        self.template()
    }
    fn note(&mut self, note: String) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    fn run(mut self) -> Result<Written> {
        let template = self.template()?;
        self.bury(&template);
        self.welcome()?;
        // Those that are new here can have lost a part of their prefab too.
        let template = self.renew()?;
        self.bury(&template);
        // One round is enough for nearly everything. A place can move from one kind of transform to
        // the other, and then what `at` means is only known after the first.
        for round in 0..4 {
            let template = self.renew()?;
            let mut all_said = true;
            for piece in &template.pieces {
                let Some(entity) = self.living.get(&piece.name).copied() else { continue };
                self.parent(&template, piece, entity);
                for name in self.all_names(piece, entity) {
                    let now = self.lift(&template, piece, entity, name);
                    if same_component(now.as_ref(), piece.get(name)) {
                        continue;
                    }
                    all_said = false;
                    if round == 3 {
                        self.note(format!("{}/{name} cannot be written exactly", self.world.label(entity)));
                    } else {
                        self.component(piece, entity, name, now);
                    }
                }
            }
            for name in std::mem::take(&mut self.needs) {
                if !template.needs.contains(&name) {
                    all_said = false;
                    add_to_list(self.doc.as_table_mut(), "needs", &name);
                }
            }
            if all_said {
                break;
            }
        }
        self.renew()?;
        if let Err(fault) = self.scenes.template(self.world.types(), &self.path) {
            self.note(format!("the file has mistakes now: {fault}"));
        }
        Ok(Written { path: self.path, text: self.doc.to_string(), notes: self.notes })
    }

    /// Say only what one component of the only entity is like.
    pub fn only(mut self, entity: Entity, now: AnyComponent) -> Result<Written> {
        for _ in 0..3 {
            let template = self.renew()?;
            let Some(piece) = self.living.keys().next().and_then(|name| template.find(name)) else { break };
            if same_component(Some(&now), piece.get(now.name())) {
                self.scenes.template(self.world.types(), &self.path)?;
                return Ok(Written { path: self.path, text: self.doc.to_string(), notes: self.notes });
            }
            self.component(piece, entity, now.name(), Some(now.clone()));
        }
        let label = self.world.label(entity);
        Err(Fault::new(format!("this value of {label}/{} cannot be written exactly", now.name())).at(&self.path, 0))
    }

    /// The keys that lead to the table of an entity.
    fn steps(&self, name: &str) -> Vec<String> {
        let mut steps = Vec::new();
        for (i, part) in name.split('.').filter(|part| !part.is_empty()).enumerate() {
            let is_top = i == 0 && Kind::of(&self.path) == Some(Kind::Scene);
            steps.push(if is_top { "entities" } else { "parts" }.to_owned());
            steps.push(part.to_owned());
        }
        steps
    }
    /// The table of an entity in this file, as it was last read.
    fn own_node(&self, name: &str) -> Option<&Node> {
        let root = &self.scenes.files.get(&self.path)?.root;
        self.steps(name).iter().try_fold(root, |node, step| node.get(step)).filter(|node| !makes_copies(node))
    }
    /// The tables that count for an entity, apart from its own in this file.
    fn below(&self, name: &str) -> Vec<Layer<'_>> {
        let own = self.own_node(name);
        let mut layers = layers(&self.scenes, &self.path, name);
        layers.retain(|layer| own.is_none_or(|own| !std::ptr::eq(own, layer.node)));
        layers
    }

    /// Take out what does not live any more.
    fn bury(&mut self, template: &Template) {
        let dead = |name: &str| !self.living.contains_key(name);
        // All copies of a table are gone, so the table goes too.
        let mut whole: BTreeMap<String, bool> = BTreeMap::new();
        for piece in &template.pieces {
            if let Some((base, _)) = copy_number(&piece.name) {
                *whole.entry(base.to_owned()).or_insert(true) &= dead(&piece.name);
            }
        }
        let gone: Vec<&Piece> = template.pieces.iter().filter(|piece| dead(&piece.name)).collect();
        for piece in gone {
            // What was inside of something goes with it.
            if piece.around.is_some_and(|at| !self.living.contains_key(&template.pieces[at].name)) {
                continue;
            }
            let (steps, name) = (self.steps(&piece.name), &piece.name);
            let Some((last, around)) = steps.split_last() else { continue };
            let below = self.below(name);
            // Below it can be a prefab of its own, which goes with the table.
            let by_others = below.iter().any(|layer| layer.copy.is_none() && self.made_elsewhere(name, layer))
                || template.is_made(piece);
            let copy = below.iter().any(|layer| layer.copy.is_some());
            if let Some(table) = self.table(around, false) {
                table.remove(last);
            }
            if let Some((base, _)) = copy_number(last).filter(|_| copy) {
                let of = join(up(name), base);
                if whole.get(&of) == Some(&true) && self.own_copies(&of) {
                    if let Some(table) = self.table(around, false) {
                        table.remove(base);
                    }
                    continue;
                }
            }
            if copy || by_others {
                if up(name).is_empty() && around.len() == 1 && around[0] == "entities" {
                    add_to_list(self.doc.as_table_mut(), "remove", last);
                } else if let Some(table) = self.table(&around[..around.len() - 1], true) {
                    add_to_list(table, "remove", &format!("parts.{last}"));
                }
            }
        }
        self.tidy();
    }
    /// Whether another table than its own makes an entity.
    fn made_elsewhere(&self, name: &str, layer: &Layer<'_>) -> bool {
        // The prefab that its own table names is not another one.
        let own = self.own_node(name).and_then(|node| node.get("prefab")).and_then(Node::text);
        let mut chain = own.map(str::to_owned);
        while let Some(prefab) = chain {
            let Some(file) = self.scenes.files.get(&Kind::Prefab.path(&prefab)) else { break };
            if std::ptr::eq(&file.root, layer.node) {
                return false;
            }
            chain = file.root.get("extends").and_then(Node::text).map(str::to_owned);
        }
        true
    }
    fn own_copies(&self, base: &str) -> bool {
        let root = self.scenes.files.get(&self.path).map(|file| &file.root);
        let node = root.and_then(|root| self.steps(base).iter().try_fold(root, |node, step| node.get(step)));
        node.is_some_and(makes_copies)
    }

    /// Delete empty tables that nothing is left of.
    fn tidy(&mut self) {
        for key in ["entities", "parts"] {
            let empty = self.doc.get(key).and_then(Item::as_table_like).is_some_and(|table| table.is_empty());
            if empty {
                self.doc.remove(key);
            }
        }
    }

    /// Make tables for entities that the file does not have yet.
    fn welcome(&mut self) -> Result<()> {
        // A prefab brings parts, so look again after each round. Parts can be deep inside.
        for _ in 0..32 {
            let template = self.renew()?;
            let mut new: Vec<(String, Entity)> = self
                .living
                .iter()
                .filter(|(name, _)| template.find(name).is_none())
                .map(|(n, e)| (n.clone(), *e))
                .collect();
            // The outer ones first, in the order of the world.
            new.retain(|(name, _)| up(name).is_empty() || template.find(up(name)).is_some());
            new.sort_by_key(|(_, entity)| *entity);
            if new.is_empty() {
                break;
            }
            for (name, entity) in new {
                let prefab = self.world.get::<Origin>(entity).and_then(|origin| origin.prefab.clone());
                let known = |prefab: &String| self.scenes.files.contains_key(&Kind::Prefab.path(prefab));
                let steps = self.steps(&name);
                if let (Some(prefab), true) = (&prefab, prefab.as_ref().is_some_and(known)) {
                    if let Some(table) = self.table(&steps, true) {
                        table.insert("prefab", toml_edit::value(prefab.as_str()));
                    }
                } else {
                    self.table(&steps, true);
                }
            }
        }
        Ok(())
    }

    /// A table of the document. New ones are made if it has to be there.
    fn table(&mut self, steps: &[String], make: bool) -> Option<&mut dyn TableLike> {
        let is_empty = self.doc.is_empty();
        let mut table: &mut dyn TableLike = self.doc.as_table_mut();
        for (i, step) in steps.iter().enumerate() {
            if table.get(step).is_none() {
                if !make {
                    return None;
                }
                table.insert(step, new_table(i + 1 == steps.len(), is_empty && i <= 1));
            }
            let item = table.get_mut(step)?;
            // A table inside of `{ }` or of `a.b = 1` has to look the same.
            table = item.as_table_like_mut()?;
        }
        Some(table)
    }

    fn parent(&mut self, template: &Template, piece: &Piece, entity: Entity) {
        if piece.name.is_empty() {
            return;
        }
        let is = self.world.parent(entity);
        let was = match &piece.parent {
            Some((_, Target::Outside(name))) => self.world.find(name),
            _ => piece.above().and_then(|at| self.living.get(&template.pieces[at].name).copied()),
        };
        if is == was && (is.is_some() || piece.parent.is_none()) {
            return;
        }
        let label = self.world.label(entity);
        if piece.around.is_some() {
            return self
                .note(format!("{label} is not attached to the entity that it belongs to, which a file cannot say"));
        }
        let steps = self.steps(&piece.name);
        let Some(parent) = is else {
            let below = self.below(&piece.name).iter().any(|layer| layer.node.get("parent").is_some());
            if let Some(table) = self.table(&steps, false) {
                table.remove("parent");
            }
            if below {
                self.note(format!("{label} has no parent any more, which this file cannot say"));
            }
            return;
        };
        match self.name_for(&piece.name, parent, template) {
            Ok(name) => {
                if let Some(table) = self.table(&steps, true) {
                    table.insert("parent", toml_edit::value(name));
                }
            }
            Err(why) => self.note(format!("{label}/parent leads to {why}, so it is left out")),
        }
    }

    /// How an entity of the file can name another one.
    fn name_for(&mut self, from: &str, target: Entity, template: &Template) -> Result<String, String> {
        if let Some(name) = self.names.get(&target) {
            return Ok(express(from, name, |name| self.living.contains_key(name)));
        }
        let Some(name) = self.world.name(target).map(str::to_owned) else {
            return Err("an entity without a name".into());
        };
        if resolve(from, &name, |name| template.by_name.get(name)).is_some() {
            return Err(format!("`{name}`, which means another one in this file"));
        }
        self.needs.insert(name.clone());
        Ok(name)
    }

    fn all_names(&self, piece: &Piece, entity: Entity) -> Vec<&'static str> {
        let mut names: BTreeSet<&'static str> = self.world.component_names(entity).into_iter().collect();
        names.extend(piece.components.iter().map(AnyComponent::name));
        names.remove(Origin::NAME);
        // The place comes first, because that is what people look for.
        let (places, others): (Vec<_>, Vec<_>) = names.into_iter().partition(|name| crate::look::PLACES.contains(name));
        places.into_iter().chain(others).collect()
    }

    /// Say what a component is like now.
    fn component(&mut self, piece: &Piece, entity: Entity, name: &'static str, now: Option<AnyComponent>) {
        let table = crate::put::table_of_copies(&piece.name).filter(|_| self.common);
        let (own, below) = match &table {
            Some(table) => {
                let root = self.scenes.files.get(&self.path).map(|file| &file.root);
                let own = root.and_then(|root| self.steps(table).iter().try_fold(root, |node, step| node.get(step)));
                let mut below = layers(&self.scenes, &self.path, &piece.name);
                below.retain(|layer| own.is_none_or(|own| !std::ptr::eq(own, layer.node)));
                (own.cloned(), below)
            }
            None => (self.own_node(&piece.name).cloned(), self.below(&piece.name)),
        };
        let own_component = own.as_ref().and_then(|own| own.get(name));
        // `at` says the position, so the component does not have to.
        let position = now.as_ref().and_then(position_of);
        let mut moved = None;
        let mut base = None;
        for layer in below.iter().rev() {
            let mut place = place_in(layer, name);
            let own_list = layer.copy.filter(|_| layer.file.path == self.path && own_position(own_component).is_none());
            let is_list = layer.node.get("at").is_some_and(|at| at.list().is_some());
            if let (Some(place), Some(index), Some(position)) = (&mut place, own_list.filter(|_| is_list), position) {
                if bits(place.position) != bits(position) {
                    place.position = position;
                    moved = Some(index);
                }
            }
            base = self.apply(base, layer.node, name, place);
        }
        // With both kinds of transform nobody could tell which one `at` means.
        let flat = name == Transform2::NAME;
        let has_both = crate::look::PLACES.iter().all(|name| self.world.component(entity, name).is_some());
        let own_at = own.as_ref().and_then(|own| own.get("at")).is_some();
        let is_new = own_position(own_component).is_none() && !piece.name.is_empty();
        let moved_away = is_new && base.as_ref().and_then(position_of).map(bits) != position.map(bits);
        let is_place = crate::look::PLACES.contains(&name);
        let has_at = is_place && !has_both && (own_at || moved_away);
        if let (true, Some(position)) = (has_at, position) {
            let place = Place { position, ..Place::default() };
            base = Some(placed(base.as_ref(), place, flat));
        }
        let says = match &now {
            None => Some(Says { body: None, remove: base.iter().map(|_| name.to_owned()).collect() }),
            Some(now) => self.minimal(base.as_ref(), now, own_component),
        };
        let Some(says) = says else {
            return self.note(format!("{}/{name} cannot be written", self.world.label(entity)));
        };
        let was_from_at = now.is_none() && (!flat || piece.transform().is_none());
        if own_at && is_place && (has_both || was_from_at) {
            let steps = self.steps(&piece.name);
            self.table(&steps, false).and_then(|table| table.remove("at"));
        }
        if let (Some(index), Some(position)) = (moved, position) {
            self.move_copy(&piece.name, index, position, flat);
        }
        if let (true, Some(position)) = (has_at && now.is_some(), position) {
            let own_at = own.as_ref().and_then(|own| own.get("at")).map(Node::value);
            let new = position_value(position, flat);
            if own_at.is_none_or(|old| !same(&old, &new)) {
                self.put(&piece.name, "at", &new);
            }
        }
        self.say(table.as_ref().unwrap_or(&piece.name), name, own_component, says);
    }

    /// The component of a living entity, with names in place of entities, as a template has it.
    fn lift(&mut self, template: &Template, piece: &Piece, entity: Entity, name: &str) -> Option<AnyComponent> {
        let mut component = self.world.copy_component(entity, name)?;
        let save = component.item().to_save();
        let mut any = false;
        for_each_entity(&save, &mut |_| any = true);
        if !any {
            return Some(component);
        }
        let mut paths = Vec::new();
        entity_paths(&save, &mut Vec::new(), &mut paths);
        // The last first, so that an item of a list can go without moving those that follow.
        for path in paths.into_iter().rev() {
            let save = component.item().to_save();
            let Some((path, value)) = reference(&component, &save, path) else { continue };
            let label = [self.world.label(entity), name.to_owned()].into_iter().chain(path.iter().cloned());
            let label = label.collect::<Vec<_>>().join("/");
            let mut handles: BTreeMap<Entity, Option<String>> = BTreeMap::new();
            for_each_entity(&value, &mut |entity| drop(handles.insert(entity, None)));
            for (target, handle) in &mut handles {
                if self.scenes.later.name(*target).is_some() {
                    continue;
                }
                if !self.world.contains(*target) {
                    self.note(format!("{label} leads to an entity that is gone, so it is left out"));
                    continue;
                }
                // The words that the file uses for it now are still right.
                let links = piece.links.iter().filter(|link| link.component == name);
                let mut known = links.flat_map(|link| &link.targets).filter(|(_, known)| match known {
                    Target::Piece(at) => self.living.get(&template.pieces[*at].name) == Some(target),
                    Target::Outside(name) => self.world.find(name) == Some(*target),
                });
                if let Some((known, _)) = known.next() {
                    *handle = Some(known.to_string());
                    continue;
                }
                match self.name_for(&piece.name, *target, template) {
                    Ok(name) => *handle = Some(self.scenes.later.handle(&name).to_string()),
                    Err(why) => self.note(format!("{label} leads to {why}, so it is left out")),
                }
            }
            let is_lost = |text: &str| {
                let entity = Entity::parse(text);
                entity.is_some_and(|entity| {
                    handles.get(&entity) == Some(&None) && self.scenes.later.name(entity).is_none()
                })
            };
            if value.as_str().is_some_and(is_lost) {
                component = self.without(&component, &path)?;
                continue;
            }
            let mut new = value;
            match &mut new {
                Value::Array(list) => list.retain(|item| !item.as_str().is_some_and(is_lost)),
                Value::Object(map) => map.retain(|key, _| !is_lost(key)),
                _ => {}
            }
            let new = replace_entities(&new, &|entity| handles.get(&entity).cloned().flatten());
            let steps: Vec<&str> = path.iter().map(String::as_str).collect();
            component.item_mut().set_at(&steps, &new, &mut Reader::strict());
        }
        Some(component)
    }

    /// A component as if one part of it had not been given. If it cannot do without this part,
    /// then without what is around it, up to nothing at all.
    fn without(&self, component: &AnyComponent, path: &[String]) -> Option<AnyComponent> {
        (1..=path.len()).rev().find_map(|depth| {
            let mut body = component.item().to_save();
            let (last, around) = path[..depth].split_last()?;
            match at_mut(&mut body, around)? {
                Value::Array(list) => drop(list.remove(last.parse().ok()?)),
                Value::Object(map) => drop(map.shift_remove(last)),
                _ => return None,
            }
            let mut reader = Reader::strict();
            let component = self.world.types().read(component.name(), &body, &mut reader)?;
            reader.problems().is_empty().then_some(component)
        })
    }

    /// What the table of one layer makes of a component.
    fn apply(
        &self,
        below: Option<AnyComponent>,
        node: &Node,
        name: &str,
        place: Option<Place>,
    ) -> Option<AnyComponent> {
        let removed = removed_by(node);
        let mut component = below.filter(|_| !removed.contains(&name));
        if let Some(own) = node.get(name) {
            component = self.read(component, name, &own.value(), &[]);
        }
        let fields: Vec<String> =
            removed.iter().filter(|path| path.contains('.')).map(|path| (*path).to_owned()).collect();
        component = self.read_removals(component, name, &fields);
        match place {
            Some(place) => Some(placed(component.as_ref(), place, name == Transform2::NAME)),
            None => component,
        }
    }

    fn read(&self, base: Option<AnyComponent>, name: &str, body: &Value, remove: &[String]) -> Option<AnyComponent> {
        let mut reader = Reader::strict().give(self.scenes.later.clone());
        let component = match base.filter(|_| !remove.iter().any(|path| path == name)) {
            Some(mut component) => {
                component.item_mut().set_at(&[], body, &mut reader);
                Some(component)
            }
            None => self.world.types().read(name, body, &mut reader),
        };
        let component = component.filter(|_| reader.problems().is_empty())?;
        self.read_removals(Some(component), name, remove)
    }
    fn read_removals(&self, component: Option<AnyComponent>, name: &str, remove: &[String]) -> Option<AnyComponent> {
        let mut component = component?;
        for path in remove {
            let Some(inside) = path.strip_prefix(name).and_then(|rest| rest.strip_prefix('.')) else { continue };
            let steps: Vec<&str> = inside.split('.').collect();
            let mut reader = Reader::strict();
            component.item_mut().set_at(&steps, &Value::Null, &mut reader);
        }
        Some(component)
    }

    /// The least that has to be said to get from what is below to what is there. `None` if there
    /// is no way to say it.
    fn minimal(&self, base: Option<&AnyComponent>, now: &AnyComponent, own: Option<&Node>) -> Option<Says> {
        let (name, goal) = (now.name(), now.item().to_save());
        // A file has names in place of handles.
        let wanted = self.with_names(&goal);
        let gives = |body: &Value, remove: &[String]| {
            let made = self.read(base.cloned(), name, body, remove);
            made.is_some_and(|made| same(&made.item().to_save(), &goal))
        };
        if !(self.keeps && own.is_some()) && base.is_some_and(|base| same(&base.item().to_save(), &goal)) {
            return Some(Says { body: None, remove: Vec::new() });
        }
        let mut found = None;
        if let Some(base) = base.map(|base| self.with_names(&base.item().to_save())) {
            // First the parts of parts, then whole fields: the keys of a map only count together.
            for depth in [usize::MAX, 1] {
                let mut remove = Vec::new();
                let body = partial(&base, &wanted, depth, &mut vec![name.to_owned()], &mut remove);
                let body = body.unwrap_or_else(|| Value::Object(Map::new()));
                if gives(&body, &remove) {
                    found = Some((body, remove));
                    break;
                }
            }
        }
        let (mut body, remove) = found.or_else(|| {
            let mut remove: Vec<String> = base.iter().map(|_| name.to_owned()).collect();
            let mut body = wanted.clone();
            drop_nulls(&mut body, &mut vec![name.to_owned()], &mut |path| {
                // Only where nothing is not the default.
                let mut more = remove.clone();
                more.push(path.join("."));
                let mut without = wanted.clone();
                drop_nulls(&mut without, &mut vec![name.to_owned()], &mut |_| {});
                if !gives(&without, &remove) {
                    remove = more;
                }
            });
            gives(&body, &remove).then(|| {
                shorten(&mut body, &mut Vec::new(), &|body| gives(body, &remove));
                (body, remove)
            })
        })?;
        // A field with two names keeps the one that the file has for it, such as `lens` for `fov`.
        if let (Value::Object(body), Some(own)) = (&mut body, own.and_then(Node::table)) {
            for (key, node) in own {
                let field = now.item().other_name(key).filter(|field| body.contains_key(*field));
                let Some(field) = field else { continue };
                let mut shown = None;
                now.item().with_part(key, &mut |part| shown = Some(part.to_value()));
                let ways = [Some(node.value()), shown].into_iter().flatten().map(|value| {
                    let mut way = body.clone();
                    way.shift_remove(field);
                    way.insert(key.clone(), value);
                    Value::Object(way)
                });
                if let Some(Value::Object(way)) = ways.into_iter().find(|way| gives(way, &remove)) {
                    *body = way;
                }
            }
        }
        // What the file says already stays as it is written.
        if let (Value::Object(body), Some(own)) = (&mut body, own.and_then(Node::table)) {
            for (key, node) in own {
                let Some(old) = body.get(key).cloned() else { continue };
                let mut try_it = body.clone();
                try_it.insert(key.clone(), node.value());
                if gives(&Value::Object(try_it), &remove) {
                    body.insert(key.clone(), node.value());
                } else {
                    body.insert(key.clone(), old);
                }
            }
        }
        // Somebody has written it, so it stays, also if it would be the same without. Only what is again as in the
        // prefab goes.
        if let Some(own) = own.filter(|_| self.keeps && gives(&body, &remove)) {
            let wanted = if base.is_none() { &wanted } else { &Value::Null };
            keep(&mut body, &own.value(), wanted, &mut Vec::new(), &|body| gives(body, &remove));
        }
        beautify(&mut body, &|body| gives(body, &remove));
        // A component that is new has to be named even if there is nothing to say about it.
        let nothing =
            body.as_object().is_some_and(Map::is_empty) && base.is_some() && !remove.iter().any(|path| path == name);
        Some(Says { body: (!nothing).then_some(body), remove })
    }

    /// Write it into the table of the entity.
    fn say(&mut self, entity: &str, name: &str, own: Option<&Node>, says: Says) {
        let steps = self.steps(entity);
        let is_there = self.table(&steps, false).is_some();
        if !is_there && says.body.is_none() && says.remove.is_empty() {
            return;
        }
        let own = own.map(|own| own.value());
        let Some(table) = self.table(&steps, true) else { return };
        clear_list(table, "remove", |path| path == name || path.split('.').next() == Some(name));
        for path in &says.remove {
            add_to_list(table, "remove", path);
        }
        let mut lost = false;
        match says.body {
            None => drop(table.remove(name)),
            Some(body) => lost = !merge(table, name, &body, own.as_ref()),
        }
        if lost {
            self.note(format!("{entity}/{name} has a value that TOML does not know"));
        }
        self.prune(steps, entity);
    }

    /// Delete a table that says nothing any more, if the entity is there without it.
    fn prune(&mut self, mut steps: Vec<String>, entity: &str) {
        if self.below(entity).is_empty() {
            return;
        }
        while self.table(&steps, false).is_some_and(|table| table.is_empty()) {
            let Some(last) = steps.pop() else { return };
            if let Some(around) = self.table(&steps, false) {
                around.remove(&last);
            }
            // The table of the entity around it has to stay, if it makes that entity.
            if !steps.last().is_some_and(|step| step == "parts") {
                return;
            }
        }
    }

    fn put(&mut self, entity: &str, key: &str, value: &Value) {
        let steps = self.steps(entity);
        if let Some(table) = self.table(&steps, true) {
            merge(table, key, value, None);
        }
    }

    /// One place in the list of a table that makes several copies.
    fn move_copy(&mut self, entity: &str, index: usize, position: [f64; 3], flat: bool) {
        let mut steps = self.steps(entity);
        let Some(last) = steps.last_mut() else { return };
        let Some(base) = copy_number(last).map(|(base, _)| base.to_owned()) else { return };
        *last = base;
        let Some(table) = self.table(&steps, false) else { return };
        let list = table.get_mut("at").and_then(Item::as_array_mut);
        if let (Some(old), Some(new)) =
            (list.and_then(|l| l.get_mut(index)), toml_value(&position_value(position, flat)))
        {
            let decor = old.decor().clone();
            *old = new;
            *old.decor_mut() = decor;
        }
    }

    /// The text of a file, where a template has handles.
    fn with_names(&self, value: &Value) -> Value {
        replace_entities(value, &|handle| self.scenes.later.name(handle))
    }
}

fn removed_by(node: &Node) -> Vec<&str> {
    let list = node.get("remove").into_iter().flat_map(|node| node.list().unwrap_or(std::slice::from_ref(node)));
    list.filter_map(Node::text).collect()
}

fn position_of(component: &AnyComponent) -> Option<[f64; 3]> {
    let space = component.get::<Transform>().map(|t| [t.position.x, t.position.y, t.position.z]);
    let flat = || component.get::<Transform2>().map(|t| [t.position.x, t.position.y, 0.]);
    space.or_else(flat).map(|position| position.map(|n| n.to_value().as_f64().unwrap_or_default()))
}
fn own_position(own: Option<&Node>) -> Option<&Node> {
    own.and_then(|own| own.get("position"))
}
/// As the transform keeps it.
fn bits(position: [f64; 3]) -> [u32; 3] {
    position.map(|n| (n as f32).to_bits())
}
fn position_value(position: [f64; 3], flat: bool) -> Value {
    position[..if flat { 2 } else { 3 }].iter().map(|n| short_number(*n)).collect()
}

/// Where `at` of a layer puts this copy.
fn place_in(layer: &Layer<'_>, component: &str) -> Option<Place> {
    let flat = component == Transform2::NAME;
    let at = layer.node.get("at").filter(|_| crate::look::PLACES.contains(&component))?;
    match (place::read(at, Some(flat), flat).ok()?.places, layer.copy) {
        (Places::One(place), None) => Some(place),
        (Places::Many(places), Some(index)) => places.get(index).copied(),
        _ => None,
    }
}

/// Whether two values give the same state. `1` and `1.0` do, `0.0` and `-0.0` do not.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            a.as_f64().map(f64::to_bits) == b.as_f64().map(f64::to_bits)
        }
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(key, a)| b.get(key).is_some_and(|b| same(a, b)))
        }
        _ => a == b,
    }
}
fn same_component(a: Option<&AnyComponent>, b: Option<&AnyComponent>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => same(&a.item().to_save(), &b.item().to_save()),
        (a, b) => a.is_none() && b.is_none(),
    }
}

fn entity_paths(value: &Value, path: &mut Vec<String>, found: &mut Vec<Vec<String>>) {
    match value {
        Value::String(text) if Entity::parse(text).is_some() => found.push(path.clone()),
        Value::Object(map) if map.keys().any(|key| Entity::parse(key).is_some()) => found.push(path.clone()),
        Value::Object(map) => {
            for (key, value) in map {
                path.push(key.clone());
                entity_paths(value, path, found);
                path.pop();
            }
        }
        Value::Array(list) => {
            for (i, value) in list.iter().enumerate() {
                path.push(i.to_string());
                entity_paths(value, path, found);
                path.pop();
            }
        }
        _ => {}
    }
}

/// The part to set for an entity at `path`. `None` if it is only text that looks like one.
fn reference(component: &AnyComponent, save: &Value, mut path: Vec<String>) -> Option<(Vec<String>, Value)> {
    let sets = |path: &[String], value: &Value| {
        let steps: Vec<&str> = path.iter().map(String::as_str).collect();
        let mut reader = Reader::strict();
        component.clone().item_mut().set_at(&steps, value, &mut reader);
        reader.problems().is_empty()
    };
    loop {
        let value = value_at(save, &path)?.clone();
        if sets(&path, &value) {
            // Text takes any words, and an entity does not.
            let words = replace_entities(&value, &|_| Some("no entity".into()));
            return (!sets(&path, &words)).then_some((path, value));
        }
        path.pop()?;
    }
}

/// The parts of `goal` that differ. What is not there any more goes to `remove`.
fn partial(
    base: &Value,
    goal: &Value,
    depth: usize,
    path: &mut Vec<String>,
    remove: &mut Vec<String>,
) -> Option<Value> {
    if same(base, goal) {
        return None;
    }
    match (base, goal) {
        (_, Value::Null) => {
            remove.push(path.join("."));
            None
        }
        (Value::Object(a), Value::Object(b))
            if depth > 0 && a.len() == b.len() && a.keys().all(|key| b.contains_key(key)) =>
        {
            let mut parts = Map::new();
            for (key, goal) in b {
                path.push(key.clone());
                if let Some(part) = partial(&a[key], goal, depth - 1, path, remove) {
                    parts.insert(key.clone(), part);
                }
                path.pop();
            }
            Some(Value::Object(parts)).filter(|parts| parts.as_object().is_some_and(|parts| !parts.is_empty()))
        }
        _ => {
            let mut whole = goal.clone();
            drop_nulls(&mut whole, path, &mut |_| {});
            Some(whole)
        }
    }
}

/// TOML has no word for nothing.
fn drop_nulls(value: &mut Value, path: &mut Vec<String>, tell: &mut dyn FnMut(&[String])) {
    match value {
        Value::Object(map) => {
            let keys: Vec<String> = map.keys().cloned().collect();
            for key in keys {
                path.push(key.clone());
                if map[&key].is_null() {
                    map.shift_remove(&key);
                    tell(path);
                } else {
                    drop_nulls(&mut map[&key], path, tell);
                }
                path.pop();
            }
        }
        Value::Array(list) => {
            for (i, item) in list.iter_mut().enumerate() {
                path.push(i.to_string());
                drop_nulls(item, path, tell);
                path.pop();
            }
        }
        _ => {}
    }
}

fn at_mut<'v>(value: &'v mut Value, path: &[String]) -> Option<&'v mut Value> {
    path.iter().try_fold(value, |value, step| match value {
        Value::Object(map) => map.get_mut(step),
        Value::Array(list) => list.get_mut(step.parse::<usize>().ok()?),
        _ => None,
    })
}

/// Bring back every field that the text has, with its own value, or with that in `wanted` if it is another one now.
fn keep(body: &mut Value, own: &Value, wanted: &Value, path: &mut Vec<String>, gives: &dyn Fn(&Value) -> bool) {
    let Value::Object(own) = own else { return };
    for (key, own) in own {
        let Some(Value::Object(there)) = at_mut(body, path) else { return };
        let old = there.clone();
        if !old.contains_key(key) {
            path.push(key.clone());
            let new = value_at(wanted, path);
            path.pop();
            let inner = own.is_object().then(|| Value::Object(Map::new()));
            let fits = [Some(own), new, inner.as_ref()].into_iter().flatten().any(|value| {
                let Some(Value::Object(there)) = at_mut(body, path) else { return false };
                there.insert(key.clone(), value.clone());
                gives(body)
            });
            if !fits && let Some(Value::Object(there)) = at_mut(body, path) {
                *there = old;
                continue;
            }
        }
        path.push(key.clone());
        keep(body, own, wanted, path, gives);
        path.pop();
    }
}

/// Leave out every field that is the same without being named.
fn shorten(body: &mut Value, path: &mut Vec<String>, gives: &dyn Fn(&Value) -> bool) {
    let steps: Vec<String> = match value_at(body, path) {
        Some(Value::Object(map)) => map.keys().cloned().collect(),
        Some(Value::Array(list)) if !list.iter().all(Value::is_number) => {
            (0..list.len()).map(|i| i.to_string()).collect()
        }
        _ => return,
    };
    for step in steps {
        if let Some(Value::Object(map)) = at_mut(body, path) {
            let mut without = map.clone();
            without.shift_remove(&step);
            let old = std::mem::replace(map, without);
            if gives(body) {
                continue;
            }
            if let Some(Value::Object(map)) = at_mut(body, path) {
                *map = old;
            }
        }
        path.push(step);
        shorten(body, path, gives);
        path.pop();
    }
}

pub(crate) fn short_number(n: f64) -> Value {
    let whole = n.fract() == 0. && n.abs() < 1e12 && !(n == 0. && n.is_sign_negative());
    if whole { (n as i64).into() } else { n.into() }
}

/// Angles in degrees, colours as `#ff8800` and `1` for `1.0`, wherever that gives exactly the same.
fn beautify(body: &mut Value, gives: &dyn Fn(&Value) -> bool) {
    fn quads(value: &Value, path: &mut Vec<String>, found: &mut Vec<Vec<String>>) {
        let children: Vec<(String, &Value)> = match value {
            Value::Array(list) if list.len() == 4 && list.iter().all(Value::is_number) => {
                return found.push(path.clone());
            }
            Value::Array(list) => list.iter().enumerate().map(|(i, value)| (i.to_string(), value)).collect(),
            Value::Object(map) => map.iter().map(|(key, value)| (key.clone(), value)).collect(),
            _ => return,
        };
        for (step, value) in children {
            path.push(step);
            quads(value, path, found);
            path.pop();
        }
    }
    fn whole(value: &mut Value) {
        match value {
            Value::Number(n) if n.is_f64() => *value = short_number(n.as_f64().unwrap_or_default()),
            Value::Array(list) => list.iter_mut().for_each(whole),
            Value::Object(map) => map.values_mut().for_each(whole),
            _ => {}
        }
    }
    let mut found = Vec::new();
    quads(body, &mut Vec::new(), &mut found);
    for path in found {
        let Some(old) = value_at(body, &path).cloned() else { continue };
        let Some(numbers) =
            old.as_array().map(|list| [0, 1, 2, 3].map(|i| list[i].as_f64().unwrap_or_default() as f32))
        else {
            continue;
        };
        for new in looks(numbers) {
            if let Some(place) = at_mut(body, &path) {
                *place = new;
            }
            if gives(body) {
                break;
            }
            if let Some(place) = at_mut(body, &path) {
                *place = old.clone();
            }
        }
    }
    let mut short = body.clone();
    whole(&mut short);
    if gives(&short) {
        *body = short;
    }
}

/// Shorter ways to write four numbers. Only one of them can be right, or none.
pub(crate) fn looks([x, y, z, w]: [f32; 4]) -> Vec<Value> {
    let mut looks = Vec::new();
    if [x, y, z, w].iter().all(|n| (0. ..=1.).contains(n)) {
        let alpha = if w == 1. { String::new() } else { format!("{:02x}", (w * 255.).round() as u8) };
        let [r, g, b] = [x, y, z].map(|n| (n * 255.).round() as u8);
        let text = format!("#{r:02x}{g:02x}{b:02x}{alpha}");
        if Color::html_is_valid(&text) {
            looks.push(text.into());
        }
        if w == 1. {
            looks.push(vec![x.to_value(), y.to_value(), z.to_value()].into());
        }
    }
    let turn = Quat::new(x, y, z, w);
    if turn.is_normalized() {
        let degrees = turn.get_euler() * (180. / std::f64::consts::PI);
        for digits in [1f64, 1e1, 1e2, 1e3, 1e4] {
            let round = |n: f32| short_number((f64::from(n) * digits).round() / digits + 0.);
            looks.push(vec![round(degrees.x), round(degrees.y), round(degrees.z)].into());
        }
        looks.push(vec![degrees.x.to_value(), degrees.y.to_value(), degrees.z.to_value()].into());
    }
    looks
}

fn toml_value(value: &Value) -> Option<toml_edit::Value> {
    Some(match value {
        Value::Null => return None,
        Value::Bool(value) => (*value).into(),
        Value::Number(n) => match (n.as_i64(), n.is_u64()) {
            (Some(n), _) => n.into(),
            (None, true) => return None,
            _ => {
                let n = n.as_f64()?;
                let is_long = n != 0. && n.is_finite() && !(1e-5..1e12).contains(&n.abs());
                // Not twenty zeros.
                let short = is_long.then(|| format!("{n:e}").parse().ok()).flatten();
                short.unwrap_or_else(|| n.into())
            }
        },
        // A `$` begins the name of a value.
        Value::String(text) if text.starts_with('$') => format!("${text}").into(),
        Value::String(text) => text.as_str().into(),
        Value::Array(list) => toml_edit::Value::Array(list.iter().map(toml_value).collect::<Option<Array>>()?),
        Value::Object(map) => {
            let mut table = InlineTable::new();
            for (key, value) in map {
                table.insert(key, toml_value(value)?);
            }
            toml_edit::Value::InlineTable(table)
        }
    })
}

/// Change a value in a table, and keep as much of the text as is still right. `own` is what the
/// text says now. `false` if there is no way to write it.
pub(crate) fn merge(table: &mut dyn TableLike, key: &str, new: &Value, own: Option<&Value>) -> bool {
    if own.is_some_and(|own| same(own, new)) && table.contains_key(key) {
        return true;
    }
    // An empty table of keys with dots, such as `gun.damage`, would vanish, so that becomes `{}`.
    let fields = new.as_object().filter(|new| !new.is_empty());
    if let (Some(inner), Some(new)) = (table.get_mut(key).and_then(Item::as_table_like_mut), fields) {
        let gone: Vec<String> =
            inner.iter().map(|(key, _)| key.to_owned()).filter(|key| !new.contains_key(key)).collect();
        gone.iter().for_each(|key| drop(inner.remove(key)));
        let others = !gone.is_empty() || new.keys().any(|key| !inner.contains_key(key));
        let mut fine = true;
        for (key, value) in new {
            fine &= merge(inner, key, value, own.and_then(|own| own.get(key)));
        }
        // The space before `}` belongs to the last value, which is another one now.
        if let Some(inline) = table.get_mut(key).and_then(Item::as_inline_table_mut).filter(|_| others) {
            inline.fmt();
        }
        return fine;
    }
    let Some(mut new) = toml_value(new) else { return false };
    match table.get_mut(key) {
        Some(Item::Value(old)) => {
            *new.decor_mut() = old.decor().clone();
            *old = new;
        }
        _ => drop(table.insert(key, Item::Value(new))),
    }
    true
}

/// Those on the way to the last one are only shown if something is in them.
fn new_table(is_last: bool, is_first: bool) -> Item {
    let mut table = Table::new();
    table.set_implicit(!is_last);
    if !is_first {
        table.decor_mut().set_prefix("\n");
    }
    Item::Table(table)
}

fn add_to_list(table: &mut dyn TableLike, key: &str, text: &str) {
    // One name can stand alone.
    let single = table.get(key).and_then(Item::as_str).map(str::to_owned);
    if single.is_some() || table.get(key).is_none() {
        table.insert(key, toml_edit::value(single.iter().map(String::as_str).collect::<Array>()));
    }
    if let Some(list) = table.get_mut(key).and_then(Item::as_array_mut) {
        if !list.iter().any(|item| item.as_str() == Some(text)) {
            list.push(text);
        }
    }
}

fn clear_list(table: &mut dyn TableLike, key: &str, gone: impl Fn(&str) -> bool) {
    let Some(item) = table.get_mut(key) else { return };
    let empty = match item.as_array_mut() {
        Some(list) => {
            list.retain(|item| !item.as_str().is_some_and(&gone));
            list.is_empty()
        }
        None => item.as_str().is_some_and(&gone),
    };
    if empty {
        table.remove(key);
    }
}
