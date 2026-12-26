//! Values as short text. Everything that is printed is paid for by somebody who reads it.
use serde_json::{Map, Value};

/// A value longer than this gets one line for each part.
const WIDTH: usize = 110;
/// How many digits a number keeps. `--json` has them all.
const DIGITS: i32 = 7;

/// One line. Keys and plain words need no quotes, and `set` and `send` can read it again.
pub fn brief(value: &Value) -> String {
    brief_with(value, DIGITS)
}

pub fn brief_with(value: &Value, digits: i32) -> String {
    let mut out = String::new();
    write(value, digits, false, &mut out);
    out
}

fn write(value: &Value, digits: i32, inside: bool, out: &mut String) {
    match value {
        Value::Number(number) => out.push_str(
            &number
                .as_f64()
                .filter(|_| number.is_f64())
                .map_or_else(|| number.to_string(), |float| shorten(float, digits)),
        ),
        Value::String(text) if is_plain(text, inside) => out.push_str(text),
        Value::Array(list) => {
            // What is nothing beside the others is zero, as in a position or a rotation.
            let size = |item: &Value| item.as_f64().map_or(0., f64::abs);
            let largest = if is_vector(list) { list.iter().map(size).fold(0., f64::max) } else { 0. };
            out.push('[');
            for (i, item) in list.iter().enumerate() {
                out.push_str(if i > 0 { ", " } else { "" });
                let is_nothing = item.is_f64() && size(item) < largest * 1e-5;
                if is_nothing { out.push('0') } else { write(item, digits, true, out) }
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            for (i, (key, item)) in map.iter().enumerate() {
                out.push_str(if i > 0 { ", " } else { "" });
                if is_plain(key, true) {
                    out.push_str(key)
                } else {
                    out.push_str(&Value::from(key.as_str()).to_string())
                }
                out.push_str(": ");
                write(item, digits, true, out);
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// Whether a text can stand without quotes and still be read as this text.
fn is_plain(text: &str, inside: bool) -> bool {
    // `{12}` stands for a part with 12 parts.
    let within = |open, close| text.strip_prefix(open).and_then(|rest| rest.strip_suffix(close));
    let outline = within('{', '}').or_else(|| within('[', ']'));
    if outline.is_some_and(|count| !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit())) {
        return true;
    }
    let word = |c: char| c.is_alphanumeric() || "_-./#".contains(c) || (!inside && c == ' ');
    // `4s` is a text, and `4` or `4e5` would be a number.
    let digit = text.starts_with(|c: char| c.is_ascii_digit()) && text.parse::<f64>().is_err();
    let first = digit || text.starts_with(|c: char| c.is_alphabetic() || "_#./".contains(c));
    first && text.chars().all(word) && !text.ends_with(' ') && !["true", "false", "null"].contains(&text)
}

fn shorten(number: f64, digits: i32) -> String {
    if number == 0.0 {
        return "0".into();
    }
    let size = number.abs().log10().floor() as i32;
    if !(-5..15).contains(&size) {
        let text = format!("{number:.*e}", (digits - 1) as usize);
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        return format!("{}e{exponent}", trim(mantissa));
    }
    trim(&format!("{number:.*}", (digits - 1 - size).max(0) as usize)).to_owned()
}

fn trim(number: &str) -> &str {
    let short = if number.contains('.') { number.trim_end_matches('0').trim_end_matches('.') } else { number };
    if short == "-0" { "0" } else { short }
}

/// `path = value`, with a line for each part of what is too long for one.
pub fn lines(path: &str, value: &Value, out: &mut Vec<String>) {
    let text = brief(value);
    let name = if path.is_empty() { String::new() } else { format!("{path} = ") };
    // Counting letters is enough to find what is far too long.
    let long = name.len() + text.len() > WIDTH;
    match value {
        Value::Object(map) if map.len() > CROWD && map.values().all(is_count) => crowd(path, map, out),
        Value::Object(map) if (long || path.is_empty()) && !map.is_empty() => {
            map.iter().for_each(|(key, item)| lines(&join(path, key), item, out));
        }
        Value::Array(list) if long && !list.iter().all(|item| item.is_number() || item.is_boolean()) => {
            list.iter().enumerate().for_each(|(i, item)| lines(&join(path, &i.to_string()), item, out));
        }
        Value::Array(list) if long => {
            let start = brief(&list[..list.len().min(12)].to_vec().into());
            out.push(format!("{name}{}, ... {} in all]", start.trim_end_matches(']'), list.len()));
        }
        _ => out.push(format!("{name}{text}")),
    }
}

/// So many parts of one thing are only named.
const CROWD: usize = 20;

/// `{7}` stands for something with 7 parts.
fn is_count(value: &Value) -> bool {
    let inner = value.as_str().and_then(|text| text.strip_prefix('{')?.strip_suffix('}'));
    inner.is_some_and(|count| !count.is_empty() && count.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Many entities in a few lines. `gate.bars-1` is told with `gate`, and `crate 1`, `crate 2` as `crate x2`.
fn crowd(path: &str, map: &Map<String, Value>, out: &mut Vec<String>) {
    let mut kinds: Vec<(&str, usize, usize)> = Vec::new();
    for key in map.keys() {
        let (whole, part) = key.split_once('.').map_or((key.as_str(), false), |(whole, _)| (whole, true));
        let kind = whole.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches([' ', '-', '_']);
        let kind = if kind.is_empty() { whole } else { kind };
        let found = kinds.iter().position(|(other, ..)| *other == kind).unwrap_or_else(|| {
            kinds.push((kind, 0, 0));
            kinds.len() - 1
        });
        if part { kinds[found].2 += 1 } else { kinds[found].1 += 1 }
    }
    out.push(format!("{path} = {{{}}}, `state {path}/NAME` shows one:", map.len()));
    let mut line = String::from(" ");
    for (i, (kind, count, parts)) in kinds.iter().enumerate() {
        let count = if *count > 1 { format!(" x{count}") } else { String::new() };
        let parts = if *parts > 0 { format!(" ({parts} parts)") } else { String::new() };
        let next = format!(" {kind}{count}{parts}{}", if i + 1 < kinds.len() { "," } else { "" });
        if line.len() + next.len() > WIDTH {
            out.push(std::mem::replace(&mut line, String::from(" ")));
        }
        line.push_str(&next);
    }
    out.push(line);
}

pub fn join(path: &str, key: &str) -> String {
    if path.is_empty() { key.to_owned() } else { format!("{path}/{key}") }
}

/// An answer of the game that nobody here knows the form of.
pub fn anything(value: &Value) -> Vec<String> {
    let mut out = Vec::new();
    match value {
        Value::Null => {}
        Value::Array(list) if list.is_empty() => {}
        Value::String(text) => out.extend(text.trim_end().lines().map(str::to_owned)),
        Value::Array(list) if list.iter().all(is_flat) => return objects(list, DIGITS),
        Value::Array(list) if list.iter().all(|item| !item.is_object() && !item.is_array()) => {
            out.push(list.iter().map(brief).collect::<Vec<_>>().join(", "));
        }
        Value::Array(list) => list.iter().enumerate().for_each(|(i, item)| lines(&i.to_string(), item, &mut out)),
        Value::Object(parts) if !parts.is_empty() => {
            for (key, part) in parts {
                match part.as_array().filter(|list| list.len() > 1 && list.iter().all(is_flat)) {
                    Some(list) => {
                        out.push(format!("{key}:"));
                        out.extend(objects(list, DIGITS).iter().map(|line| format!("  {line}")));
                    }
                    None => lines(key, part, &mut out),
                }
            }
        }
        other => lines("", other, &mut out),
    }
    out
}

/// What `tune --changes` answers: a line for each value, and below it what is left to do for one from the code.
pub fn changes(value: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let text = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_owned();
    for one in value["changes"].as_array().into_iter().flatten() {
        let mut place = text(one, "file");
        if let Some(line) = one["line"].as_u64().filter(|line| *line > 0) {
            place += &format!(":{line}");
        }
        let whom = match &one["counts_for"] {
            Value::Array(all) => all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" or "),
            other => other.as_str().unwrap_or_default().to_owned(),
        };
        if !whom.is_empty() {
            place += &format!(" ({whom})");
        }
        let change = match one["reads"].as_array().map(Vec::as_slice) {
            Some([Value::String(before), Value::String(now)]) => format!("{before} -> {now}"),
            _ => arrow(&one["before"], &one["now"], DIGITS),
        };
        out.push(format!("{}: {} {change}  {place}", text(one, "state"), text(one, "path")).trim_end().to_owned());
        for (key, before) in [("why", "  "), ("text", "  is: "), ("new", "  would be: "), ("fault", "  ")] {
            let said = text(one, key);
            out.extend((!said.is_empty()).then(|| format!("{before}{said}")));
        }
    }
    if out.is_empty() {
        out.push("nothing was changed".into());
    }
    out.extend(value["panel"].as_str().map(|panel| format!("the panel is {panel}")));
    out
}

/// What `inspect` answers. Of what cannot be seen only the names matter.
pub fn seen(value: &Value) -> Vec<String> {
    let mut value = value.clone();
    let mut away = Vec::new();
    for (list, why, before) in [("hidden", "hidden_by", "hidden by "), ("outside", "where", "outside, ")] {
        let Some(things) = value.as_object_mut().and_then(|parts| parts.remove(list)) else { continue };
        let mut groups: Vec<(String, Vec<&str>)> = Vec::new();
        for thing in things.as_array().into_iter().flatten() {
            let [name, why] = ["entity", why].map(|key| thing[key].as_str().unwrap_or_default());
            let why = if thing["tiny"] == true { "too small to see".into() } else { format!("{before}{why}") };
            match groups.iter_mut().find(|(known, _)| *known == why) {
                Some((_, names)) => names.push(name),
                None => groups.push((why, vec![name])),
            }
        }
        away.extend(groups.iter().map(|(why, names)| format!("{why}: {}", names.join(", "))));
    }
    let mut out = anything(&value);
    out.extend(away);
    out
}

/// A list of things as a table, with fewer digits.
pub fn table_of(list: &Value, digits: i32) -> Vec<String> {
    let list = list.as_array().map(Vec::as_slice).unwrap_or_default();
    if list.is_empty() || !list.iter().all(is_flat) { Vec::new() } else { objects(list, digits) }
}

fn is_flat(value: &Value) -> bool {
    value.as_object().is_some_and(|map| !map.is_empty() && map.values().all(|item| brief(item).len() < 60))
}

/// Things of one kind as a table with a column for each key.
fn objects(list: &[Value], digits: i32) -> Vec<String> {
    let mut keys: Vec<&str> = Vec::new();
    for key in list.iter().filter_map(Value::as_object).flat_map(Map::keys) {
        if !keys.contains(&key.as_str()) {
            keys.push(key);
        }
    }
    let row = |item: &Value| {
        keys.iter().map(|key| item.get(*key).map_or_else(String::new, |cell| brief_with(cell, digits))).collect()
    };
    let rows: Vec<Vec<String>> = list.iter().map(row).collect();
    table(&keys, &rows)
}

/// Columns below their names. The last one is not filled up.
pub fn table(head: &[&str], rows: &[Vec<String>]) -> Vec<String> {
    let width = |column: usize| {
        let cells = rows.iter().filter_map(|row| row.get(column)).map(|cell| cell.chars().count());
        cells.chain([head[column].chars().count()]).max().unwrap_or(0)
    };
    let widths: Vec<usize> = (0..head.len()).map(width).collect();
    let line = |cells: &mut dyn Iterator<Item = &str>| {
        let mut line = String::new();
        for (cell, width) in cells.zip(&widths) {
            line.push_str(cell);
            line.extend(std::iter::repeat_n(' ', width + 2 - cell.chars().count().min(*width)));
        }
        line.trim_end().to_owned()
    };
    let mut out = vec![line(&mut head.iter().copied())];
    out.extend(rows.iter().map(|row| line(&mut row.iter().map(String::as_str))));
    out
}

/// The smallest parts of a value with their paths. A short list of numbers such as a position is one part.
pub fn leaves(path: &str, value: &Value, out: &mut Vec<(String, Value)>) {
    match value {
        Value::Object(map) if !map.is_empty() => {
            map.iter().for_each(|(key, item)| leaves(&join(path, key), item, out));
        }
        Value::Array(list) if !list.is_empty() && !is_vector(list) => {
            list.iter().enumerate().for_each(|(i, item)| leaves(&join(path, &i.to_string()), item, out));
        }
        _ => out.push((path.to_owned(), value.clone())),
    }
}

fn is_vector(list: &[Value]) -> bool {
    list.len() <= 4 && list.iter().all(Value::is_number)
}

/// One part that differs between two states. A part that came has no `old`, and one that is gone no `new`.
pub struct Change<'a> {
    pub path: String,
    pub old: Option<&'a Value>,
    pub new: Option<&'a Value>,
}

/// What differs between two states, a line for each part. A part that came or went is told as a whole.
pub fn diff(path: &str, before: &Value, after: &Value, out: &mut Vec<String>) {
    let mut changes = Vec::new();
    changed(path, before, after, &mut changes);
    out.extend(changes.iter().map(|change| match (change.old, change.new) {
        (Some(old), Some(new)) => format!("{}: {}", change.path, arrow(old, new, DIGITS)),
        (Some(old), None) => format!("- {}", clip(&change.path, old)),
        (None, new) => format!("+ {}", clip(&change.path, new.unwrap_or(&Value::Null))),
    }));
}

/// `old -> new`, with as many digits as it takes to see the difference.
pub fn arrow(old: &Value, new: &Value, digits: i32) -> String {
    let pair = |digits| (brief_with(old, digits), brief_with(new, digits));
    let shown = [digits, DIGITS].into_iter().map(pair).find(|(old, new)| old != new);
    let (old, new) = shown.unwrap_or_else(|| (old.to_string(), new.to_string()));
    format!("{old} -> {new}")
}

/// The parts that [`diff`] tells of.
pub fn changed<'a>(path: &str, before: &'a Value, after: &'a Value, out: &mut Vec<Change<'a>>) {
    if before == after {
        return;
    }
    match (before, after) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, old) in a {
                match b.get(key) {
                    Some(new) => changed(&join(path, key), old, new, out),
                    None => out.push(Change { path: join(path, key), old: Some(old), new: None }),
                }
            }
            for (key, new) in b.iter().filter(|(key, _)| !a.contains_key(*key)) {
                out.push(Change { path: join(path, key), old: None, new: Some(new) });
            }
        }
        (Value::Array(a), Value::Array(b)) if !(is_vector(a) && is_vector(b)) => {
            for i in 0..a.len().max(b.len()) {
                let path = join(path, &i.to_string());
                match (a.get(i), b.get(i)) {
                    (Some(old), Some(new)) => changed(&path, old, new, out),
                    (old, new) => out.push(Change { path, old, new }),
                }
            }
        }
        _ => out.push(Change { path: path.to_owned(), old: Some(before), new: Some(after) }),
    }
}

pub fn clip(path: &str, value: &Value) -> String {
    let text = brief(value);
    match text.char_indices().nth(WIDTH) {
        Some((end, _)) => format!("{path} = {}...", &text[..end]),
        None => format!("{path} = {text}"),
    }
}

/// What `controls` says is still down after another state came. Nothing if the hands are empty.
pub fn held(controls: &Value) -> Option<String> {
    let parts = |of: &str| controls[of].as_object().cloned().unwrap_or_default();
    let actions = parts("actions").into_iter().filter(|(_, one)| one["held"] == true).map(|(name, _)| name);
    let axes = parts("axes").into_iter().filter_map(|(name, one)| {
        let value = one["value"].as_f64().filter(|value| *value != 0.)?;
        Some(format!("axis {name} = {value}"))
    });
    let all: Vec<String> = actions.chain(axes).collect();
    (!all.is_empty()).then(|| format!("still held, because the controls are no part of the state: {}", all.join(", ")))
}

/// So many values that do not change are told.
const STILL: usize = 6;

/// Values over time: one row for each look, one column for each part that changes. Rows that say the same are one, unless
/// `all` is wanted. A part that is `hidden` is only named.
pub fn history(rows: &[(u64, Vec<(String, Value)>)], hidden: impl Fn(&str) -> bool, all: bool) -> Vec<String> {
    let mut paths: Vec<&str> = Vec::new();
    for (path, _) in rows.iter().flat_map(|(_, parts)| parts) {
        if !paths.contains(&path.as_str()) {
            paths.push(path);
        }
    }
    let at = |parts: &[(String, Value)], path: &str| {
        parts.iter().find(|(p, _)| p == path).map_or_else(|| "-".into(), |(_, value)| brief_with(value, 5))
    };
    let (mut moving, mut still, mut left) = (Vec::new(), Vec::new(), 0);
    for path in paths {
        if !all && hidden(path) {
            left += 1;
            continue;
        }
        let column: Vec<String> = rows.iter().map(|(_, parts)| at(parts, path)).collect();
        if column.len() > 1 && column.iter().all(|cell| *cell == column[0]) {
            still.push(format!("{path} = {}", column[0]));
        } else {
            moving.push((path, column));
        }
    }
    let mut out = Vec::new();
    if !moving.is_empty() {
        // The part of the path that all columns share stands once above them.
        let shared =
            if moving.len() == 1 { 0 } else { shared(&moving.iter().map(|(path, _)| *path).collect::<Vec<_>>()) };
        if shared > 0 {
            out.push(format!("in {}", &moving[0].0[..shared]));
        }
        let head: Vec<&str> = ["tick"].into_iter().chain(moving.iter().map(|(path, _)| &path[shared..])).collect();
        let mut cells: Vec<Vec<String>> = Vec::new();
        // The tick at which the last row begins.
        let mut first = 0;
        for (i, (tick, _)) in rows.iter().enumerate() {
            let own = moving.iter().map(|(_, column)| column[i].clone());
            match cells.last_mut() {
                Some(last) if !all && last.iter().skip(1).cloned().eq(own.clone()) => {
                    last[0] = format!("{first}-{tick}")
                }
                _ => {
                    first = *tick;
                    cells.push([tick.to_string()].into_iter().chain(own).collect());
                }
            }
        }
        out.extend(table(&head, &cells));
    }
    let more = if all { 0 } else { still.len().saturating_sub(STILL) };
    if !still.is_empty() {
        let more = if more > 0 { format!(", and {more} more") } else { String::new() };
        out.push(format!(
            "unchanged: {}{more}",
            still[..still.len().min(if all { usize::MAX } else { STILL })].join(", ")
        ));
    }
    if left + more > 0 {
        let notes = if left > 0 {
            format!("left out: {} that the engine notes for itself. ", crate::compile::many(left, "value"))
        } else {
            String::new()
        };
        out.push(format!("{notes}`--all` shows all values and rows"));
    }
    out
}

/// How many bytes of whole keys all paths begin with.
fn shared(paths: &[&str]) -> usize {
    let first = paths[0];
    let same = |other: &&str| first.bytes().zip(other.bytes()).take_while(|(a, b)| a == b).count();
    let least = paths.iter().map(same).min().unwrap_or(0);
    // A path that another begins with keeps its last key.
    first.as_bytes()[..least.min(first.len().saturating_sub(1))]
        .iter()
        .rposition(|byte| *byte == b'/')
        .map_or(0, |at| at + 1)
}

/// The first lines, and how to get the others.
pub fn cut(mut text: Vec<String>, most: usize, advice: &str) -> Vec<String> {
    if text.len() > most {
        let more = text.len() - most;
        text.truncate(most);
        text.push(format!("... {more} more lines: {advice}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words;
    use serde_json::json;

    #[test]
    fn a_crowd_is_told_by_its_kinds() {
        let mut world = Map::new();
        for i in 1..=30 {
            world.insert(format!("gate.bar-{i}"), "{6}".into());
            world.insert(format!("crate {i}"), "{7}".into());
        }
        world.insert("gate".into(), "{4}".into());
        world.insert("7".into(), "{1}".into());
        let mut out = Vec::new();
        lines("", &json!({"score": 3, "world": world}), &mut out);
        let told = ["score = 3", "world = {62}, `state world/NAME` shows one:", "  gate (30 parts), crate x30, 7"];
        assert_eq!(out, told);
        // A few are shown as they are.
        out.clear();
        lines("world", &json!({"a": "{2}", "b": "{3}"}), &mut out);
        assert_eq!(out, ["world = {a: {2}, b: {3}}"]);
    }

    #[test]
    fn what_somebody_has_tuned_is_told_with_its_place() {
        let told = changes(&json!({"panel": "open", "changes": [
            {"path": "hero/legs/speed", "before": 6.5, "now": 9, "state": "saved", "file": "assets/prefabs/hero.toml",
                "line": 1, "counts_for": "every `hero`"},
            {"path": "stone/legs/jumps", "before": 1, "now": 3, "state": "code", "file": "src/main.rs", "line": 2,
                "text": "jumps: 1", "new": "jumps: 3"},
        ]}));
        let hero = "saved: hero/legs/speed 6.5 -> 9  assets/prefabs/hero.toml:1 (every `hero`)";
        let stone = "code: stone/legs/jumps 1 -> 3  src/main.rs:2";
        assert_eq!(told, [hero, stone, "  is: jumps: 1", "  would be: jumps: 3", "the panel is open"]);
        assert_eq!(changes(&json!({"changes": []})), ["nothing was changed"]);
    }

    #[test]
    fn numbers_keep_seven_digits() {
        assert_eq!(brief(&json!([1.2e-9, 0.01, 3.9])), "[0, 0.01, 3.9]");
        assert_eq!(brief(&json!([1.2e-9, 0.0])), "[1.2e-9, 0]");
        for (number, text) in [
            (0.30000000000000004, "0.3"),
            (-1.23456789, "-1.234568"),
            (123456.789, "123456.8"),
            (1234567890.5, "1234567890"),
            (0.000012345678, "0.00001234568"),
            (1.0e-9, "1e-9"),
            (6.02214076e23, "6.022141e23"),
            (5.0, "5"),
            (100.0, "100"),
            (-0.0, "0"),
            (0.99999999, "1"),
        ] {
            assert_eq!(brief(&json!(number)), text);
        }
        assert_eq!(brief(&json!(9_007_199_254_740_993_i64)), "9007199254740993");
    }

    #[test]
    fn what_is_shown_can_be_read_again() {
        let value = json!({"name": "big crate", "kind": "crate-2", "at": [1.5, 0, -2], "on": true, "text": "true",
            "empty": "", "number": "5", "large": "4e5", "time": "4s", "id": "3v0", "odd key": {"a": null}, "quote": "say \"hi\"", "list": [], "é": "ü"});
        let text = brief(&value);
        assert!(
            text.starts_with("{name: \"big crate\", kind: crate-2, at: [1.5, 0, -2], on: true, text: \"true\""),
            "{text}"
        );
        assert_eq!(words::json(&text.as_str().into()).unwrap(), value);
        assert!(text.contains("number: \"5\", large: \"4e5\", time: 4s, id: 3v0"), "{text}");
        assert_eq!(brief(&json!("two words")), "two words");
        assert_eq!(brief(&json!({"a": "{12}", "b": "[3]"})), "{a: {12}, b: [3]}");
    }

    #[test]
    fn long_values_get_a_line_for_each_part() {
        let mut out = Vec::new();
        lines("player", &json!({"at": [1, 2], "health": 5}), &mut out);
        assert_eq!(out, ["player = {at: [1, 2], health: 5}"]);
        out.clear();
        let long = "x".repeat(100);
        lines("p", &json!({"text": long, "in": {"a": 1}, "grid": vec![0; 400]}), &mut out);
        assert_eq!(out[0], format!("p/text = {long}"));
        assert_eq!(out[1..], ["p/in = {a: 1}", "p/grid = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, ... 400 in all]"]);
    }

    #[test]
    fn differences() {
        let before = json!({"a": {"at": [0, 0], "hp": 5}, "b": 1, "list": [1, 2, 3, 4, 5], "x": 0.1});
        let after =
            json!({"a": {"at": [1, 0], "hp": 5}, "c": {"d": "e"}, "list": [1, 2, 3, 4], "x": 0.10000000000000002});
        let mut out = Vec::new();
        diff("", &before, &after, &mut out);
        assert_eq!(
            out,
            ["a/at: [0, 0] -> [1, 0]", "- b = 1", "- list/4 = 5", "x: 0.1 -> 0.10000000000000002", "+ c = {d: e}"]
        );
    }

    #[test]
    fn tables_over_time() {
        let row = |tick: u64, y: f64| {
            (
                tick,
                vec![("w/p/y".to_owned(), json!(y)), ("w/p/hp".to_owned(), json!(3)), ("w/q".to_owned(), json!(tick))],
            )
        };
        let rows = [row(8, 1.0), row(10, 0.123456)];
        assert_eq!(
            history(&rows, |_| false, false),
            ["in w/", "tick  p/y      q", "8     1        8", "10    0.12346  10", "unchanged: w/p/hp = 3"]
        );
        // Something that is gone after a while leaves a gap.
        let rows =
            [(1, vec![("a".to_owned(), json!(1)), ("b".to_owned(), json!(5))]), (2, vec![("a".to_owned(), json!(2))])];
        assert_eq!(history(&rows, |_| false, false), ["tick  a  b", "1     1  5", "2     2  -"]);
        let controls =
            json!({"actions": {"jump": {"held": true}, "dash": {"held": false}}, "axes": {"right": {"value": 1.0}}});
        assert!(held(&controls).unwrap().ends_with(": jump, axis right = 1"), "{:?}", held(&controls));
        assert_eq!(held(&json!({"actions": {}, "axes": {"right": {"value": 0}}})), None);
        assert_eq!(history(&[(1, vec![("w/p/y".to_owned(), json!(1))])], |_| false, false), ["tick  w/p/y", "1     1"]);
    }

    #[test]
    fn answers_of_any_form() {
        assert_eq!(anything(&json!([{"pass": "sky", "ms": 1.5}, {"pass": "ball"}])), ["pass  ms", "sky   1.5", "ball"]);
        assert_eq!(anything(&json!(["rest", "high"])), ["rest, high"]);
        assert_eq!(anything(&json!("two\nlines\n")), ["two", "lines"]);
        assert_eq!(anything(&Value::Null), Vec::<String>::new());
        assert_eq!(cut(vec!["a".into(), "b".into(), "c".into()], 1, "use --all"), ["a", "... 2 more lines: use --all"]);
    }

    #[test]
    fn rows_that_say_the_same_are_one() {
        let row = |tick, y: f64| {
            let still = (0..9).map(|i| (format!("w/p/s{i}"), json!(0)));
            (
                tick,
                [("w/p/y".to_owned(), json!(y)), ("w/p/note".to_owned(), json!(tick))]
                    .into_iter()
                    .chain(still)
                    .collect(),
            )
        };
        let rows = [row(0, 1.), row(2, 1.), row(4, 1.), row(6, 3.)];
        let note = |path: &str| path.ends_with("note");
        let short = [
            "tick  w/p/y",
            "0-4   1",
            "6     3",
            "unchanged: w/p/s0 = 0, w/p/s1 = 0, w/p/s2 = 0, w/p/s3 = 0, w/p/s4 = 0, w/p/s5 = 0, and 3 more",
            "left out: 1 value that the engine notes for itself. `--all` shows all values and rows",
        ];
        assert_eq!(history(&rows, note, false), short);
        let all = history(&rows, note, true);
        assert!(all.len() == 7 && all[1] == "tick  y  note" && all[6].ends_with("w/p/s8 = 0"), "{all:?}");
    }

    #[test]
    fn what_a_picture_shows_is_a_table() {
        let value = json!({
            "size": [64, 36],
            "entities": [{"entity": "wall", "share": 0.5}, {"entity": "ball", "share": 0.1, "hidden_by": "wall"}],
            "hidden": [{"entity": "coin", "rect": [1, 2, 3, 4], "hidden_by": "wall"}, {"entity": "arm", "tiny": true}],
            "outside": [{"entity": "a", "where": "left"}, {"entity": "b", "where": "right"}, {"entity": "c", "where": "left"}],
            "texts": [{"text": "won"}],
        });
        let expected = [
            "size = [64, 36]",
            "entities:",
            "  entity  share  hidden_by",
            "  wall    0.5",
            "  ball    0.1    wall",
            "texts = [{text: won}]",
            "hidden by wall: coin",
            "too small to see: arm",
            "outside, left: a, c",
            "outside, right: b",
        ];
        assert_eq!(seen(&value), expected);
    }
}
