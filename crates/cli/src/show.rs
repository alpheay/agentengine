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
            out.push('[');
            for (i, item) in list.iter().enumerate() {
                out.push_str(if i > 0 { ", " } else { "" });
                write(item, digits, true, out);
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

pub fn join(path: &str, key: &str) -> String {
    if path.is_empty() { key.to_owned() } else { format!("{path}/{key}") }
}

/// An answer of the game that nobody here knows the form of.
pub fn anything(value: &Value) -> Vec<String> {
    let mut out = Vec::new();
    match value {
        Value::Null => {}
        Value::String(text) => out.extend(text.trim_end().lines().map(str::to_owned)),
        Value::Array(list) if !list.is_empty() && list.iter().all(is_flat) => return objects(list),
        Value::Array(list) if list.iter().all(|item| !item.is_object() && !item.is_array()) => {
            out.push(list.iter().map(brief).collect::<Vec<_>>().join(", "));
        }
        Value::Array(list) => list.iter().enumerate().for_each(|(i, item)| lines(&i.to_string(), item, &mut out)),
        other => lines("", other, &mut out),
    }
    out
}

fn is_flat(value: &Value) -> bool {
    value.as_object().is_some_and(|map| !map.is_empty() && map.values().all(|item| brief(item).len() < 60))
}

/// Things of one kind as a table with a column for each key.
fn objects(list: &[Value]) -> Vec<String> {
    let mut keys: Vec<&str> = Vec::new();
    for key in list.iter().filter_map(Value::as_object).flat_map(Map::keys) {
        if !keys.contains(&key.as_str()) {
            keys.push(key);
        }
    }
    let row = |item: &Value| keys.iter().map(|key| item.get(*key).map_or_else(String::new, brief)).collect();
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
    (!all.is_empty()).then(|| format!("still held, because a save does not have the controls: {}", all.join(", ")))
}

/// Values over time: one row for each look, one column for each part that changes.
pub fn history(rows: &[(u64, Vec<(String, Value)>)]) -> Vec<String> {
    let mut paths: Vec<&str> = Vec::new();
    for (path, _) in rows.iter().flat_map(|(_, parts)| parts) {
        if !paths.contains(&path.as_str()) {
            paths.push(path);
        }
    }
    let at = |parts: &[(String, Value)], path: &str| {
        parts.iter().find(|(p, _)| p == path).map_or_else(|| "-".into(), |(_, value)| brief_with(value, 5))
    };
    let (mut moving, mut still) = (Vec::new(), Vec::new());
    for path in paths {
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
        let row = |(i, (tick, _)): (usize, &(u64, _))| {
            [tick.to_string()].into_iter().chain(moving.iter().map(|(_, column)| column[i].clone())).collect()
        };
        let cells: Vec<Vec<String>> = rows.iter().enumerate().map(row).collect();
        out.extend(table(&head, &cells));
    }
    if !still.is_empty() {
        out.push(format!("unchanged: {}", still.join(", ")));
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
    fn numbers_keep_seven_digits() {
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
            history(&rows),
            ["in w/", "tick  p/y      q", "8     1        8", "10    0.12346  10", "unchanged: w/p/hp = 3"]
        );
        // Something that is gone after a while leaves a gap.
        let rows =
            [(1, vec![("a".to_owned(), json!(1)), ("b".to_owned(), json!(5))]), (2, vec![("a".to_owned(), json!(2))])];
        assert_eq!(history(&rows), ["tick  a  b", "1     1  5", "2     2  -"]);
        let controls =
            json!({"actions": {"jump": {"held": true}, "dash": {"held": false}}, "axes": {"right": {"value": 1.0}}});
        assert!(held(&controls).unwrap().ends_with(": jump, axis right = 1"), "{:?}", held(&controls));
        assert_eq!(held(&json!({"actions": {}, "axes": {"right": {"value": 0}}})), None);
        assert_eq!(history(&[(1, vec![("w/p/y".to_owned(), json!(1))])]), ["tick  w/p/y", "1     1"]);
    }

    #[test]
    fn answers_of_any_form() {
        assert_eq!(anything(&json!([{"pass": "sky", "ms": 1.5}, {"pass": "ball"}])), ["pass  ms", "sky   1.5", "ball"]);
        assert_eq!(anything(&json!(["rest", "high"])), ["rest, high"]);
        assert_eq!(anything(&json!("two\nlines\n")), ["two", "lines"]);
        assert_eq!(anything(&Value::Null), Vec::<String>::new());
        assert_eq!(cut(vec!["a".into(), "b".into(), "c".into()], 1, "use --all"), ["a", "... 2 more lines: use --all"]);
    }
}
