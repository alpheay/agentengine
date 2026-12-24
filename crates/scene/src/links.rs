//! References to entities by name.
//!
//! A component of a template holds handles that stand for names, see [`Later`]. A link says where
//! they are, so that the real entities can be put in.
use agentengine_reflect::{Key, Reader, Value};
use agentengine_world::{AnyComponent, Entity, Later};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// Of the same template.
    Piece(usize),
    /// Something that is in the world before.
    Outside(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Link {
    pub component: &'static str,
    /// The smallest part that can be set as a whole.
    pub path: Vec<String>,
    /// What to set there, with the handles.
    pub value: Value,
    pub targets: Vec<(Entity, Target)>,
}

/// All places in a component that name an entity.
pub(crate) fn find_links(component: &AnyComponent, later: &Later) -> Vec<Link> {
    let whole = component.item().to_save();
    let mut paths = Vec::new();
    search(&whole, &mut Vec::new(), later, &mut paths);
    let mut links: Vec<Link> = Vec::new();
    for mut path in paths {
        // The items of a set, for example, can only be set together.
        let value = loop {
            let value = crate::build::value_at(&whole, &path).cloned().unwrap_or_default();
            if path.is_empty() || can_set(component, &path, &value) {
                break value;
            }
            path.pop();
        };
        if links.iter().any(|link| link.path == path) {
            continue;
        }
        let mut targets = Vec::new();
        for_each_entity(&value, &mut |entity| {
            if later.name(entity).is_some() && !targets.iter().any(|(known, _)| *known == entity) {
                targets.push((entity, Target::Outside(String::new())));
            }
        });
        links.push(Link { component: component.name(), path, value, targets });
    }
    links
}

fn can_set(component: &AnyComponent, path: &[String], value: &Value) -> bool {
    let steps: Vec<&str> = path.iter().map(String::as_str).collect();
    let mut reader = Reader::strict();
    component.clone().item_mut().set_at(&steps, value, &mut reader);
    reader.problems().is_empty()
}

fn search(value: &Value, path: &mut Vec<String>, later: &Later, found: &mut Vec<Vec<String>>) {
    let stands = |text: &str| Entity::parse(text).is_some_and(|entity| later.name(entity).is_some());
    match value {
        Value::String(text) if stands(text) => found.push(path.clone()),
        Value::Object(map) if map.keys().any(|key| stands(key)) => found.push(path.clone()),
        Value::Object(map) => {
            for (key, value) in map {
                path.push(key.clone());
                search(value, path, later, found);
                path.pop();
            }
        }
        Value::Array(list) => {
            for (i, value) in list.iter().enumerate() {
                path.push(i.to_string());
                search(value, path, later, found);
                path.pop();
            }
        }
        _ => {}
    }
}

/// Every text that looks like an entity, also as a key.
pub(crate) fn for_each_entity(value: &Value, visit: &mut dyn FnMut(Entity)) {
    match value {
        Value::String(text) => Entity::parse(text).into_iter().for_each(visit),
        Value::Object(map) => {
            for (key, value) in map {
                Entity::parse(key).into_iter().for_each(&mut *visit);
                for_each_entity(value, visit);
            }
        }
        Value::Array(list) => list.iter().for_each(|value| for_each_entity(value, visit)),
        _ => {}
    }
}

/// Write something else in place of entities.
pub(crate) fn replace_entities(value: &Value, new: &dyn Fn(Entity) -> Option<String>) -> Value {
    let text = |text: &str| Entity::parse(text).and_then(new);
    match value {
        Value::String(old) => text(old).map_or_else(|| value.clone(), Value::String),
        Value::Object(map) => {
            let pair = |(key, value): (&String, &Value)| {
                (text(key).unwrap_or_else(|| key.clone()), replace_entities(value, new))
            };
            Value::Object(map.iter().map(pair).collect())
        }
        Value::Array(list) => list.iter().map(|value| replace_entities(value, new)).collect(),
        other => other.clone(),
    }
}

/// The entity around `player.gun` is `player`, and around `player` it is nothing, or the root.
pub(crate) fn up(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(around, _)| around)
}

/// What a name means to an entity. It is looked for inside of this entity, then inside of the
/// one around it, and so on. `.` is the entity itself, `..` the one around it, and `/` begins
/// at the top.
pub(crate) fn resolve<T>(from: &str, name: &str, find: impl Fn(&str) -> Option<T>) -> Option<T> {
    use crate::build::join;
    if let Some(name) = name.strip_prefix('/') {
        return find(name).filter(|_| !name.is_empty());
    }
    if name.starts_with('.') {
        let mut place = from.to_owned();
        for step in name.split('/') {
            place = match step {
                "." => place,
                // Nothing is around the root.
                ".." if place.is_empty() => return None,
                ".." => up(&place).to_owned(),
                name => join(&place, name),
            };
        }
        return find(&place);
    }
    if name.is_empty() {
        return None;
    }
    let mut around = from;
    loop {
        if let Some(found) = find(&join(around, name)) {
            return Some(found);
        }
        if around.is_empty() {
            return None;
        }
        around = up(around);
    }
}

/// The shortest name by which an entity means another one of the same file.
pub(crate) fn express(from: &str, target: &str, is_there: impl Fn(&str) -> bool) -> String {
    let find = |name: &str| is_there(name).then(|| name.to_owned());
    if target.is_empty() {
        // The root of a prefab has no name, and can only be reached from below.
        let steps = from.split('.').filter(|step| !step.is_empty()).count();
        return if steps == 0 { ".".into() } else { vec![".."; steps].join("/") };
    }
    let mut short = target;
    // Leave out what both have in common, as long as it still means the same.
    let mut around = from;
    while !around.is_empty() {
        if let Some(rest) = target.strip_prefix(around).and_then(|rest| rest.strip_prefix('.')) {
            short = rest;
            break;
        }
        around = up(around);
    }
    for name in [short, target] {
        if resolve(from, name, find).as_deref() == Some(target) {
            return name.to_owned();
        }
    }
    format!("/{target}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_looked_for_from_the_inside() {
        let names = ["player", "player.gun", "player.gun.sight", "player.hand", "gun", "ship", "ship.gun"];
        let find = |from: &str, name: &str| {
            resolve(from, name, |name| names.contains(&name).then(|| name.to_owned())).unwrap_or_default()
        };
        assert_eq!(find("player", "gun"), "player.gun");
        assert_eq!(find("player.gun.sight", "hand"), "player.hand");
        assert_eq!(find("player.hand", "ship.gun"), "ship.gun");
        assert_eq!(find("player", "/gun"), "gun");
        assert_eq!((find("player.gun", ".."), find("player.gun", ".")), ("player".into(), "player.gun".into()));
        assert_eq!(find("player.gun", "../hand"), "player.hand");
        assert_eq!((find("player", ".."), find("ship", "hand"), find("ship", "")), Default::default());
        for from in names {
            for target in names {
                let name = express(from, target, |name| names.contains(&name));
                assert_eq!(find(from, &name), target, "{name} from {from}");
            }
        }
        // In a prefab the root has no name.
        let names = ["", "gun", "gun.sight"];
        for from in names {
            for target in names {
                let name = express(from, target, |name| names.contains(&name));
                let found = resolve(from, &name, |name| names.contains(&name).then(|| name.to_owned()));
                assert_eq!(found.as_deref(), Some(target), "{name} from {from}");
            }
        }
    }
}
