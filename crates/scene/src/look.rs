//! What agents ask about scenes: what is in one, where a value comes from, and what differs.
use crate::build::{Piece, Template, join_path, value_at};
use crate::file::{File, Kind, Node, short};
use crate::layers::{Layer, copy_number, layers};
use crate::reload::{compare, describe, named};
use crate::{Origin, Scenes};
use agentengine_core::{Fault, Result, Vec3};
use agentengine_reflect::{Change, Component, Reflect, Value, brief, closest};
use agentengine_world::{Transform, Transform2, Types, World};
use std::fmt;
use std::fmt::Write;
use std::sync::Arc;

pub(crate) const PLACES: [&str; 2] = [Transform::NAME, Transform2::NAME];

/// Changes in few lines: the same one of many entities is told once. A path without `/` is a
/// whole entity, which is new, gone or described in a few words.
pub fn summary(changes: &[Change]) -> String {
    let mut groups: Vec<(String, Vec<&Change>)> = Vec::new();
    for change in changes {
        let (_, inside) = change.path.split_once('/').unwrap_or_default();
        let key = if inside.is_empty() {
            change.path.clone()
        } else {
            format!("/{inside} {} {}", change.before, change.after)
        };
        match groups.iter_mut().find(|(known, _)| *known == key) {
            Some((_, group)) => group.push(change),
            None => groups.push((key, vec![change])),
        }
    }
    let mut out = String::new();
    for (_, group) in groups {
        let line = group[0].to_string();
        let _ = match group.len() {
            1 => writeln!(out, "{line}"),
            more => writeln!(out, "{line}, and the same for {} more", more - 1),
        };
    }
    out
}

fn numbers(list: &[f32]) -> String {
    let list: Vec<String> = list.iter().map(|n| ((f64::from(*n) * 1e3).round() / 1e3 + 0.).to_string()).collect();
    format!("[{}]", list.join(", "))
}

fn position(piece: &Piece) -> Option<Vec<f32>> {
    let space = piece.transform().map(|t| vec![t.position.x, t.position.y, t.position.z]);
    space.or_else(|| piece.transform2().map(|t| vec![t.position.x, t.position.y]))
}

pub(crate) fn place_of(piece: &Piece) -> Option<String> {
    position(piece).map(|position| numbers(&position))
}

/// Where a value is decided.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// What was asked for.
    pub path: String,
    /// What the files say. `null` if there is nothing.
    pub value: Value,
    /// What it is in the world, if the game has changed it since.
    pub living: Option<Value>,
    /// File, line and the text of that line. The first decides, the others would without it.
    pub lines: Vec<(String, u32, String)>,
    /// Something to add, such as that it is a default.
    pub note: String,
}

impl Source {
    fn add(&mut self, file: &File, at: u32) {
        let (line, _) = file.place(at);
        if !self.lines.iter().any(|(known, number, _)| *known == file.path && *number == line) {
            self.lines.push((file.path.clone(), line, file.line(line).to_owned()));
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} = {}", self.path, brief(&self.value))?;
        if let Some(living) = &self.living {
            write!(f, ", and {} in the world now", brief(living))?;
        }
        if !self.note.is_empty() {
            write!(f, "\n  {}", self.note)?;
        }
        for (i, (file, line, text)) in self.lines.iter().enumerate() {
            // All of them count for a whole entity.
            let instead = if i == 0 || !self.path.contains('/') { "" } else { "instead of " };
            write!(f, "\n  {instead}{}", format!("{file}:{line}: {text}").trim_end())?;
        }
        Ok(())
    }
}

impl Scenes {
    /// A scene or prefab by name: `level`, `prefabs/hero` or `prefabs/hero.toml`.
    fn named(&self, types: &Types, name: &str) -> Result<Arc<Template>> {
        let whole = name.strip_suffix(".toml").unwrap_or(name);
        let direct = format!("{whole}.toml");
        let paths = [direct, Kind::Scene.path(whole), Kind::Prefab.path(whole)];
        match paths.iter().find(|path| self.files.contains_key(*path)) {
            Some(path) => self.template(types, path),
            None => {
                let fix = closest(name, self.scenes().chain(self.prefabs()));
                Err(Fault::new(format!("there is no scene or prefab `{name}`")).fix(fix))
            }
        }
    }

    /// A scene or prefab as a short tree: names, prefabs, places and components.
    pub fn outline(&self, types: &Types, name: &str) -> Result<String> {
        let template = self.named(types, name)?;
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); template.pieces.len()];
        let mut top = Vec::new();
        for (i, piece) in template.pieces.iter().enumerate() {
            match piece.above() {
                Some(above) => children[above].push(i),
                None => top.push(i),
            }
        }
        let count = template.pieces.len();
        let mut out = format!("{}: {count} {}\n", template.file, if count == 1 { "entity" } else { "entities" });
        tree(&template, &children, &top, 0, &mut out);
        for name in &template.needs {
            let _ = writeln!(out, "needs {name}");
        }
        Ok(out)
    }

    /// What differs between a scene or prefab here and one of `other`, such as the same one
    /// before a change: entities that are new or gone, and every value that differs.
    pub fn diff(&self, types: &Types, name: &str, other: &Self, other_name: &str) -> Result<Vec<Change>> {
        let (before, after) = (self.named(types, name)?, other.named(types, other_name)?);
        let mut changes = Vec::new();
        // The parts of an entity that is new or gone are not told of.
        let whole = |a: &Template, b: &Template, piece: &Piece| {
            b.find(&piece.name).is_none() && piece.around.is_none_or(|at| b.find(&a.pieces[at].name).is_some())
        };
        for piece in before.pieces.iter().filter(|piece| whole(&before, &after, piece)) {
            changes.push(Change { path: piece.name.clone(), before: describe(piece), after: Value::Null });
        }
        for piece in &after.pieces {
            let Some(old) = before.find(&piece.name) else {
                if whole(&after, &before, piece) {
                    changes.push(Change { path: piece.name.clone(), before: Value::Null, after: describe(piece) });
                }
                continue;
            };
            let text = |text: Option<&String>| text.map_or(Value::Null, |text| text.as_str().into());
            let mut say = |inside: &str, before: Value, after: Value| {
                if before != after {
                    changes.push(Change { path: join_path(&[&piece.name, inside]), before, after });
                }
            };
            say("prefab", text(old.prefab.as_ref()), text(piece.prefab.as_ref()));
            say("parent", text(old.parent.as_ref().map(|p| &p.0)), text(piece.parent.as_ref().map(|p| &p.0)));
            let gone = old.components.iter().map(|c| c.name()).filter(|name| piece.get(name).is_none());
            for name in piece.components.iter().map(|c| c.name()).chain(gone) {
                let (a, b) = (named(&before, old, name), named(&after, piece, name));
                let mut parts = Vec::new();
                compare(&a, &b, &mut Vec::new(), &mut parts);
                for part in parts {
                    let at = |value: &Value| value_at(value, &part).cloned().unwrap_or_default();
                    say(&join_path(&[name, &part.join("/")]), at(&a), at(&b));
                }
            }
        }
        Ok(changes)
    }

    /// The line that decides a value, such as `player/health/now`, and what it overrides.
    ///
    /// If the entity lives, it also tells whether the game has changed the value. Otherwise it is
    /// looked for in all scenes, so for files alone an empty world with the types is enough.
    pub fn where_from(&self, world: &World, path: &str) -> Result<Source> {
        let path = path.trim_matches('/');
        let (name, inside) = path.split_once('/').unwrap_or((path, ""));
        let living = world.find(name);
        let origin = living.and_then(|entity| world.get::<Origin>(entity));
        let (file, inner) = match origin {
            Some(origin) => (origin.file.clone(), origin.name.clone()),
            None if living.is_some() => {
                return Err(Fault::new(format!("`{name}` comes from no file: the program has made it")));
            }
            None => self.search(world.types(), name)?,
        };
        let template = self.template(world.types(), &file)?;
        let piece = template.find(&inner).ok_or_else(|| {
            Fault::new(format!("{file} has no `{inner}` any more")).fix("reload it, or load it again")
        })?;
        let layers = layers(self, &file, &inner);
        let mut source =
            Source { path: path.into(), value: Value::Null, living: None, lines: Vec::new(), note: String::new() };
        if inside.is_empty() {
            layers.iter().for_each(|layer| source.add(layer.file, layer.node.key));
            source.value = describe(piece);
            return Ok(source);
        }
        let steps: Vec<&str> = inside.split('/').collect();
        let (component, rest) = (steps[0], &steps[1..]);
        if component == "parent" {
            source.value = piece.parent.as_ref().map_or(Value::Null, |(name, _)| name.as_str().into());
            layers
                .iter()
                .filter_map(|layer| Some((layer.file, layer.node.get("parent")?)))
                .for_each(|(file, node)| source.add(file, node.key));
            return Ok(source);
        }
        let whole = piece.get(component).map(|_| named(&template, piece, component));
        let found = whole.as_ref().and_then(|whole| value_at(whole, rest));
        // Parts of a vector have names, but are shown as a list.
        let part = piece.get(component).and_then(|c| agentengine_reflect::find(c.item(), &rest.join("/")).ok());
        source.value = found.cloned().or_else(|| part?.pop().map(|(_, value)| value)).unwrap_or_default();
        let other = piece.get(component).and_then(|component| otherwise(component.item(), rest));
        for layer in &layers {
            let (at, last) = says_either(layer, component, rest, other.as_deref());
            at.into_iter().for_each(|at| source.add(layer.file, at));
            if last {
                break;
            }
        }
        if source.lines.is_empty() {
            let known = piece.components.iter().map(|c| c.name());
            if piece.get(component).is_none() {
                return Err(Fault::new(format!("`{name}` has no `{component}`")).fix(closest(component, known)));
            }
            source.note = format!("no file says it, so it is the default of `{component}`, which is given here:");
            let at = layers.iter().filter_map(|layer| Some((layer.file, layer.node.get(component)?.key)));
            at.for_each(|(file, at)| source.add(file, at));
        }
        if let Some(entity) = living.filter(|_| piece.links.iter().all(|link| link.component != component)) {
            let at =
                |item: &dyn Reflect| agentengine_reflect::find(item, &rest.join("/")).ok().and_then(|mut v| v.pop());
            let now = world.component(entity, component).and_then(at).map(|(_, value)| value);
            let then = piece.get(component).and_then(|c| at(c.item())).map(|(_, value)| value);
            source.living = (now != then).then(|| now.unwrap_or_default());
        }
        Ok(source)
    }

    /// The scene, or else the prefab, that has an entity.
    fn search(&self, types: &Types, name: &str) -> Result<(String, String)> {
        let mut names = Vec::new();
        for scene in self.names_of(Kind::Scene) {
            let path = Kind::Scene.path(scene);
            let Some(template) = self.template_in(types, &path, &[]) else { continue };
            if template.find(name).is_some() {
                return Ok((path, name.to_owned()));
            }
            names.extend(template.names().map(str::to_owned));
        }
        let (prefab, inner) = name.split_once('.').unwrap_or((name, ""));
        let path = Kind::Prefab.path(prefab);
        if self.files.contains_key(&path) {
            return Ok((path, inner.to_owned()));
        }
        let fix = closest(name, names.iter().map(String::as_str));
        Err(Fault::new(format!("no entity is called `{name}`, neither in the world nor in a scene")).fix(fix))
    }
}

/// Where a layer decides a value, and whether nothing below it counts.
pub(crate) fn says(layer: &Layer<'_>, component: &str, rest: &[&str]) -> (Option<u32>, bool) {
    let path = [&[component], rest].concat().join(".");
    let removed =
        layer.node.get("remove").into_iter().flat_map(|node| node.list().unwrap_or(std::slice::from_ref(node)));
    let removed = removed.filter(|node| node.text().is_some_and(|text| text == component || text == path));
    let removed = removed.map(|node| node.at).next();
    if let Some(at) =
        layer.node.get("at").filter(|_| PLACES.contains(&component) && rest.first().is_none_or(|p| *p == "position"))
    {
        // One of a list has a line of its own.
        let own = layer.copy.and_then(|index| at.list()?.get(index));
        return (Some(own.unwrap_or(at).key), !rest.is_empty());
    }
    let Some(mut node) = layer.node.get(component) else { return (removed, removed.is_some()) };
    for step in rest {
        let next = match node.table() {
            Some(table) => table.get(*step),
            // The value is given in one piece, such as a position.
            None => return (Some(list_item(node, step)), true),
        };
        match next {
            Some(next) => node = next,
            None => return (removed, removed.is_some()),
        }
    }
    (Some(node.key), node.table().is_none() || removed.is_some())
}

/// The same for a field that can be written in two ways. `other` is the path with its other name.
pub(crate) fn says_either(
    layer: &Layer<'_>,
    component: &str,
    rest: &[&str],
    other: Option<&[&str]>,
) -> (Option<u32>, bool) {
    match (says(layer, component, rest), other) {
        ((None, false), Some(other)) => says(layer, component, other),
        (found, _) => found,
    }
}

/// The path with the other name of its last field, if that can be written in two ways: `fov` for `lens`.
pub(crate) fn otherwise<'a>(item: &dyn Reflect, path: &[&'a str]) -> Option<Vec<&'a str>> {
    let (first, rest) = path.split_first()?;
    if rest.is_empty() {
        return item.other_name(first).map(|name| vec![name]);
    }
    let mut found = None;
    item.with_part(first, &mut |part| found = otherwise(part, rest));
    found.map(|rest| [&[*first], &rest[..]].concat())
}

fn list_item(node: &Node, step: &str) -> u32 {
    let item = step.parse::<usize>().ok().and_then(|i| node.list()?.get(i));
    item.map_or(node.key, |item| item.key)
}

fn tree(template: &Template, children: &[Vec<usize>], list: &[usize], depth: usize, out: &mut String) {
    let piece = |i: usize| &template.pieces[i];
    // What copies have in common.
    let looks = |i: usize| {
        let names: Vec<&str> = piece(i).components.iter().map(|c| c.name()).filter(|n| !PLACES.contains(n)).collect();
        let base = copy_number(&piece(i).name).map(|(base, _)| base.to_owned());
        // A plan has hundreds of walls.
        let base = if piece(i).made.is_some() { Some(String::new()) } else { base };
        (base, piece(i).prefab.clone(), names, inner(template, children, i))
    };
    let mut rest = list.to_vec();
    while let Some(first) = rest.first().copied() {
        let same = looks(first);
        let group: Vec<usize> = if piece(first).made.is_some() {
            rest.extract_if(.., |i| looks(*i) == same).collect()
        } else {
            let count = if same.0.is_some() { rest.iter().take_while(|i| looks(**i) == same).count() } else { 1 };
            rest.drain(..count).collect()
        };
        let count = group.len();
        let around = piece(first).above().map_or("", |at| piece(at).name.as_str());
        // Inside of its entity a part is shown by the last word.
        let own = |i: usize| {
            let name = piece(i).name.as_str();
            let inside =
                name.strip_prefix(around).filter(|_| !around.is_empty()).and_then(|name| name.strip_prefix('.'));
            inside.unwrap_or(if name.is_empty() { short(&template.file) } else { name }).to_owned()
        };
        let mut line = "  ".repeat(depth);
        line += &own(first);
        if count > 1 {
            line += &format!(" to {} ({count})", own(group[count - 1]));
        }
        if let Some(prefab) = &piece(first).prefab {
            line += &format!(" = {prefab}");
        }
        if count > 3 {
            line += &within(group.iter().filter_map(|i| position(piece(*i))));
        } else {
            let places: Vec<String> = group.iter().filter_map(|i| place_of(piece(*i))).collect();
            if !places.is_empty() {
                line += &format!(" at {}", places.join(", "));
            }
        }
        if let (1, Some(transform)) = (count, piece(first).transform()) {
            let turn = transform.rotation.get_euler() * (180. / std::f64::consts::PI);
            if turn.length() > 0.01 {
                line += &format!(" turned {}", numbers(&[turn.x, turn.y, turn.z]));
            }
            if transform.scale != Vec3::ONE {
                line += &format!(" scaled {}", numbers(&[transform.scale.x, transform.scale.y, transform.scale.z]));
            }
        }
        if !same.2.is_empty() {
            line += &format!(": {}", same.2.join(", "));
        }
        let _ = writeln!(out, "{line}");
        tree(template, children, &children[first], depth + 1, out);
    }
}

/// Everything below an entity, to see whether two are alike.
fn inner(template: &Template, children: &[Vec<usize>], at: usize) -> String {
    let mut text = String::new();
    for child in &children[at] {
        let piece = &template.pieces[*child];
        let name = piece.name.rsplit('.').next().unwrap_or_default();
        let _ = write!(text, "{name}={:?}({})", piece.prefab, inner(template, children, *child));
    }
    text
}

fn within(places: impl Iterator<Item = Vec<f32>>) -> String {
    let mut range: Option<(Vec<f32>, Vec<f32>)> = None;
    for place in places {
        let (least, most) = range.get_or_insert_with(|| (place.clone(), place.clone()));
        for i in 0..place.len().min(least.len()) {
            (least[i], most[i]) = (least[i].min(place[i]), most[i].max(place[i]));
        }
    }
    range.map_or_else(String::new, |(least, most)| format!(" within {} to {}", numbers(&least), numbers(&most)))
}
