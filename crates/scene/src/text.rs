//! Any TOML file that somebody has written: change one value of it, and read its comments.
use crate::put::as_before;
use crate::write::merge;
use agentengine_core::{Fault, Result};
use agentengine_reflect::Value;
use toml_edit::{Array, DocumentMut, Item, Table, TableLike};

/// Put a value into a text. `path` are the keys that lead to it, and the numbers of the items in lists. Comments, order
/// and everything else stay. Returns the text and the line of the value.
pub fn put_text(text: &str, path: &[&str], value: &Value) -> Result<(String, u32)> {
    let mut doc = text.parse::<DocumentMut>().map_err(|e| Fault::new(e.message().to_owned()))?;
    let missing = || {
        Fault::new(format!("{value} cannot be written to `{}`", path.join("/")))
            .fix("the path has to lead to a value of the file, or to a new key in one of its tables")
    };
    let done = match path.split_first() {
        Some((first, rest)) => into_table(doc.as_table_mut(), first, rest, value),
        None => false,
    };
    if !done {
        return Err(missing());
    }
    let text = doc.to_string();
    let line = line_of_text(&text, path);
    Ok((text, line))
}

fn into_table(table: &mut dyn TableLike, key: &str, rest: &[&str], value: &Value) -> bool {
    let Some((next, rest)) = rest.split_first() else {
        let old = table.get(key).map(plain).unwrap_or_default();
        return merge(table, key, &as_before(&old, value), None);
    };
    if table.get(key).is_none() {
        table.insert(key, Item::Table(Table::new()));
    }
    match table.get_mut(key) {
        Some(Item::ArrayOfTables(list)) => {
            let inner = next.parse().ok().and_then(|i| list.get_mut(i));
            match (inner, rest.split_first()) {
                (Some(inner), Some((key, rest))) => into_table(inner, key, rest, value),
                _ => false,
            }
        }
        Some(item) if item.is_array() => item.as_array_mut().is_some_and(|list| into_list(list, next, rest, value)),
        Some(item) => item.as_table_like_mut().is_some_and(|inner| into_table(inner, next, rest, value)),
        None => false,
    }
}

fn into_list(list: &mut Array, at: &str, rest: &[&str], value: &Value) -> bool {
    let Some(item) = at.parse().ok().and_then(|i: usize| list.get_mut(i)) else { return false };
    match rest.split_first() {
        Some((next, rest)) => match item {
            toml_edit::Value::Array(inner) => into_list(inner, next, rest, value),
            toml_edit::Value::InlineTable(inner) => into_table(inner, next, rest, value),
            _ => false,
        },
        None => {
            // A table with one entry has everything that writes a value.
            let mut one = Table::new();
            one.insert("x", Item::Value(item.clone()));
            let new = as_before(&plain(&Item::Value(item.clone())), value);
            if !merge(&mut one, "x", &new, None) {
                return false;
            }
            let Some(Item::Value(new)) = one.remove("x") else { return false };
            *item = new;
            true
        }
    }
}

/// An item without its comments.
fn plain(item: &Item) -> Value {
    match item {
        Item::Value(toml_edit::Value::String(text)) => text.value().as_str().into(),
        Item::Value(toml_edit::Value::Integer(n)) => (*n.value()).into(),
        Item::Value(toml_edit::Value::Float(n)) => (*n.value()).into(),
        Item::Value(toml_edit::Value::Boolean(on)) => (*on.value()).into(),
        Item::Value(toml_edit::Value::Array(list)) => {
            list.iter().map(|item| plain(&Item::Value(item.clone()))).collect()
        }
        Item::ArrayOfTables(list) => list.iter().map(|table| plain(&Item::Table(table.clone()))).collect(),
        item => match item.as_table_like() {
            Some(table) => Value::Object(table.iter().map(|(key, item)| (key.to_owned(), plain(item))).collect()),
            None => Value::Null,
        },
    }
}

/// The values of a text. A mistake in it has its line.
pub fn read_text(text: &str) -> Result<Value> {
    let doc = text.parse::<DocumentMut>().map_err(|e| {
        let line = e.span().map_or(0, |span| text[..span.start.min(text.len())].matches('\n').count() as u32 + 1);
        Fault::new(e.message().to_owned()).at("", line)
    })?;
    Ok(plain(doc.as_item()))
}

/// The line where the last part of a path is written that the text has. 0 if it has none of them.
pub fn line_of_text(text: &str, path: &[&str]) -> u32 {
    let mut found = 0;
    // Only what was read keeps the places in the text.
    let Ok(doc) = toml_edit::Document::parse(text) else { return 0 };
    let mut note = |span: Option<std::ops::Range<usize>>| {
        if let Some(span) = span {
            found = text[..span.start].matches('\n').count() as u32 + 1;
        }
    };
    let mut item = doc.as_item();
    let mut values = None::<&toml_edit::Value>;
    for step in path {
        if let Some(value) = values {
            let next = match value {
                toml_edit::Value::Array(list) => step.parse().ok().and_then(|i: usize| list.get(i)),
                toml_edit::Value::InlineTable(table) => table.get(step),
                _ => None,
            };
            let Some(next) = next else { break };
            note(next.span());
            values = Some(next);
            continue;
        }
        if let Item::ArrayOfTables(list) = item {
            // The fields below it find their own lines.
            let Some(table) = step.parse().ok().and_then(|i: usize| list.get(i)) else { break };
            note(table.span());
            let rest = &path[path.iter().position(|one| std::ptr::eq(one, step)).unwrap_or(0) + 1..];
            if let Some((key, _)) = rest.split_first().and_then(|(key, _)| table.get_key_value(key)) {
                note(key.span());
            }
            return found;
        }
        let Some((key, next)) = item.as_table_like().and_then(|table| table.get_key_value(step)) else { break };
        note(key.span());
        match next {
            Item::Value(value) => values = Some(value),
            next => item = next,
        }
    }
    found
}

/// What the comments of a text say about its values, by path: the lines above a key, and what stands behind the value.
pub fn notes_of_text(text: &str) -> Vec<(String, String)> {
    let mut notes = Vec::new();
    if let Ok(doc) = text.parse::<DocumentMut>() {
        table_notes(doc.as_table(), "", &mut notes);
    }
    notes
}

fn table_notes(table: &Table, at: &str, notes: &mut Vec<(String, String)>) {
    for (name, item) in table {
        let path = if at.is_empty() { name.to_owned() } else { format!("{at}/{name}") };
        let above = |decor: &toml_edit::Decor| comment(decor.prefix().and_then(|raw| raw.as_str()).unwrap_or_default());
        let mut said = Vec::new();
        match item {
            Item::Value(value) => {
                if let Some(key) = table.key(name) {
                    said.push(above(key.leaf_decor()));
                }
                said.push(comment(value.decor().suffix().and_then(|raw| raw.as_str()).unwrap_or_default()));
            }
            Item::Table(inner) => {
                said.push(above(inner.decor()));
                said.push(comment(inner.decor().suffix().and_then(|raw| raw.as_str()).unwrap_or_default()));
                table_notes(inner, &path, notes);
            }
            Item::ArrayOfTables(list) => {
                for (i, inner) in list.iter().enumerate() {
                    table_notes(inner, &format!("{path}/{i}"), notes);
                }
            }
            Item::None => {}
        }
        said.retain(|text| !text.is_empty());
        if !said.is_empty() {
            notes.push((path, said.join(" ")));
        }
    }
}

/// The lines of the last block: an empty line parts it from what belongs to the file or to the value before.
fn comment(raw: &str) -> String {
    let mut lines = Vec::new();
    for line in raw.trim_end_matches([' ', '\t']).lines().map(str::trim) {
        match line.strip_prefix('#') {
            Some(line) => lines.push(line.trim()),
            None => lines.clear(),
        }
    }
    lines.join(" ")
}
