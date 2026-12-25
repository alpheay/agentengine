//! Reading and changing state by path.
use crate::{Kind, Map, Reader, Reflect, StateHash, Value, exact};
use agentengine_core::{Fault, Result};

/// Everything at `path`, each with its own path. Keys are joined by `/`. `*` stands for any
/// characters within one key, and may match nothing. The empty path is the whole.
pub fn find(root: &dyn Reflect, path: &str) -> Result<Vec<(String, Value)>> {
    visit(root, path, &mut |item| item.to_value())
}

/// Like [`find`], but only down to `depth`: `{12}` stands for an object with 12 parts.
/// Use it to look around in a large state.
pub fn outline(root: &dyn Reflect, path: &str, depth: usize) -> Result<Vec<(String, Value)>> {
    visit(root, path, &mut |item| shallow(item, depth))
}

fn shallow(item: &dyn Reflect, depth: usize) -> Value {
    if item.part_kind() == Kind::Leaf {
        return item.to_value();
    }
    let mut parts = Vec::new();
    item.each_part(&mut |part| {
        parts.push((part.key.to_owned(), if depth == 0 { Value::Null } else { shallow(part.item, depth - 1) }));
    });
    match (item.part_kind(), depth) {
        (Kind::List, 0) => format!("[{}]", parts.len()).into(),
        (_, 0) => format!("{{{}}}", parts.len()).into(),
        (Kind::List, _) => parts.into_iter().map(|(_, value)| value).collect(),
        _ => Value::Object(parts.into_iter().collect::<Map<_, _>>()),
    }
}

/// What somebody has written to compare with the parts at `path`, as the state writes it: for an enum `You` is `you`.
/// `None` if not all of these parts are enums, so that the text counts as it is. `several` says that it is a list.
///
/// A name that no variant has is a fault. The two could never be equal, and nobody should wait for that.
pub fn meant(root: &dyn Reflect, path: &str, text: &str, several: bool) -> Result<Option<String>> {
    let (mut known, mut only) = (Vec::new(), true);
    visit(root, path, &mut |item| {
        only &= !item.variants().is_empty();
        known.extend(item.variants());
        Value::Null
    })?;
    known.sort_unstable();
    known.dedup();
    if !only || known.is_empty() {
        return Ok(None);
    }
    let name = |name: &str| {
        let cause = || format!("`{path}` is never `{name}`: it has no such variant");
        exact(&known, name).ok_or_else(|| Fault::new(cause()).fix(closest(name, known.iter().copied())))
    };
    let one = |value: Value| -> Result<Value> {
        Ok(match value {
            Value::String(text) => name(&text)?.into(),
            // With its data.
            Value::Object(map) if map.len() == 1 => {
                let pairs = map.into_iter().map(|(key, data)| Ok((name(&key)?.to_owned(), data)));
                Value::Object(pairs.collect::<Result<_>>()?)
            }
            Value::Null => Value::Null,
            other => name(&other.to_string())?.into(),
        })
    };
    let value = serde_json::from_str(text).unwrap_or_else(|_| Value::from(text));
    Ok(Some(match value {
        Value::Array(all) if several => all.into_iter().map(one).collect::<Result<Value>>()?.to_string(),
        value => match one(value)? {
            Value::String(name) => name,
            other => other.to_string(),
        },
    }))
}

type Look<'a> = &'a mut dyn FnMut(&dyn Reflect) -> Value;

fn visit(root: &dyn Reflect, path: &str, look: Look<'_>) -> Result<Vec<(String, Value)>> {
    let keys: Vec<&str> = split(path);
    let mut found = Vec::new();
    descend(root, &keys, "", false, look, &mut found)?;
    Ok(found)
}

fn split(path: &str) -> Vec<&str> {
    let path = path.trim_matches('/');
    if path.is_empty() { Vec::new() } else { path.split('/').collect() }
}

fn descend(
    item: &dyn Reflect,
    keys: &[&str],
    at: &str,
    starred: bool,
    look: Look<'_>,
    found: &mut Vec<(String, Value)>,
) -> Result<()> {
    let Some((key, rest)) = keys.split_first() else {
        found.push((at.to_owned(), look(item)));
        return Ok(());
    };
    let join = |key: &str| if at.is_empty() { key.to_owned() } else { format!("{at}/{key}") };
    let mut result = Ok(());
    if key.contains('*') {
        item.each_part(&mut |part| {
            if result.is_ok() && fits(key, part.key) {
                result = descend(part.item, rest, &join(part.key), true, look, found);
            }
        });
        return result;
    }
    let here = item.with_part(key, &mut |part| result = descend(part, rest, &join(key), starred, look, found));
    // Not every match of a star has all the parts.
    if here || starred {
        return result;
    }
    let mut keys = Vec::new();
    item.each_part(&mut |part| keys.push(part.key.to_owned()));
    let place = if at.is_empty() { String::new() } else { format!(" in `{at}`") };
    let cause = if keys.is_empty() {
        format!("there is no `{key}`{place}: it has no parts")
    } else {
        format!("there is no `{key}`{place}")
    };
    Err(Fault::new(cause).fix(advice(key, keys.iter().map(String::as_str))))
}

/// Whether `text` fits a pattern in which `*` stands for any characters.
pub fn fits(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = parts.next().and_then(|first| text.strip_prefix(first)) else { return false };
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(part);
        }
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.is_empty()
}

/// Like [`closest`], for a part of a path. `player.health` is how the code of a program writes it.
pub(crate) fn advice<'a>(key: &str, known: impl Iterator<Item = &'a str> + Clone) -> String {
    match key.split_once('.') {
        Some((first, _)) if known.clone().any(|name| name == first) => {
            format!("a path is written with `/`: `{}`", key.replace('.', "/"))
        }
        _ => closest(key, known),
    }
}

/// Advice for a name that does not exist: the one that was probably meant, or all.
pub fn closest<'a>(name: &str, known: impl Iterator<Item = &'a str>) -> String {
    let known: Vec<&str> = known.collect();
    let lower = name.to_lowercase();
    let best = known.iter().map(|k| (distance(&lower, &k.to_lowercase()), *k)).min();
    match best {
        Some((far, best)) if far <= 1 + name.len() / 4 => format!("did you mean `{best}`?"),
        None => String::new(),
        _ if known.len() <= 24 => format!("use one of: {}", known.join(", ")),
        _ => format!("use one of {}: {}, ...", known.len(), known[..16].join(", ")),
    }
}

/// How many letters have to change.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = corner + usize::from(x != *y);
            corner = row[j + 1];
            row[j + 1] = change.min(corner + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

/// Change what is at `path`. `text` is JSON or plain text. After a fault everything is as before.
pub fn write(root: &mut dyn Reflect, path: &str, text: &str) -> Result<()> {
    let plain = Value::String(text.to_owned());
    match serde_json::from_str::<Value>(text) {
        // `5` can also be a name.
        Ok(value) => write_value(root, path, &value).or_else(|fault| {
            if value.is_string() { Err(fault) } else { write_value(root, path, &plain).map_err(|_| fault) }
        }),
        Err(_) => write_value(root, path, &plain),
    }
}

/// Like [`write`], with a value.
pub fn write_value(root: &mut dyn Reflect, path: &str, value: &Value) -> Result<()> {
    let keys = split(path);
    if path.contains('*') {
        return Err(Fault::new("only one part can be changed at a time").fix("use a path without `*`"));
    }
    let before = Seen::at(root, path, &keys);
    let mut reader = Reader::strict();
    root.set_at(&keys, value, &mut reader);
    // Many types have changed nothing then, and a type can count its changes.
    if !reader.problems().is_empty() && before != Seen::at(root, path, &keys) {
        if let Some(Seen { saved, transient }) = before {
            root.set_at(&keys, &saved, &mut Reader::tolerant());
            for (keys, value) in transient {
                let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
                root.set_at(&keys, &value, &mut Reader::tolerant());
            }
        }
    }
    reader.finish()
}

/// A part of the state, to put it back after a mistake.
#[derive(PartialEq)]
struct Seen {
    saved: Value,
    /// What a save leaves out, by its keys.
    transient: Vec<(Vec<String>, Value)>,
}

impl Seen {
    fn at(root: &dyn Reflect, path: &str, keys: &[&str]) -> Option<Self> {
        let mut transient = Vec::new();
        let saved = visit(root, path, &mut |item| {
            loose(item, &mut keys.iter().map(|key| (*key).to_owned()).collect(), &mut transient);
            item.to_save()
        });
        Some(Self { saved: saved.ok()?.pop()?.1, transient })
    }
}

/// All parts that are not saved, by their keys.
fn loose(item: &dyn Reflect, at: &mut Vec<String>, found: &mut Vec<(Vec<String>, Value)>) {
    if item.part_kind() == Kind::Leaf {
        return;
    }
    item.each_part(&mut |part| {
        at.push(part.key.to_owned());
        if part.saved {
            loose(part.item, at, found);
        } else {
            found.push((at.clone(), part.item.to_value()));
        }
        at.pop();
    });
}

/// The hash of a whole state.
pub fn state_hash(root: &dyn Reflect) -> u64 {
    let mut hash = StateHash::new();
    root.hash_state(&mut hash);
    hash.finish()
}

/// Which one of its variants an enum is at the moment, by its name as in JSON. `None` for what is no enum.
pub fn variant(item: &dyn Reflect) -> Option<String> {
    if item.variants().is_empty() {
        return None;
    }
    if item.part_kind() == Kind::Leaf {
        return match item.to_value() {
            Value::String(name) => Some(name),
            _ => None,
        };
    }
    let mut name = None;
    item.each_part(&mut |part| {
        name.get_or_insert_with(|| part.key.to_owned());
    });
    name
}
