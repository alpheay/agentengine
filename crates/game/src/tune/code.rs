//! A value that comes from the program and not from a file: the line of code that most likely says it.
use super::rows::{numbers, same, short, told};
use agentengine_reflect::Value;
use std::path::{Path, PathBuf};

/// A line of code, and how it would say the new value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// From the folder of the game, such as `src/hero.rs`.
    pub file: String,
    pub line: u32,
    pub text: String,
    /// Empty if nobody can tell from the line alone.
    pub new: String,
}

/// More code than a game has.
const MOST: usize = 2000;

/// Look for `field` of the type `kind` that was `before` and shall be `now`. `None` if the code never names the field
/// nor the type.
pub fn find(folder: &Path, kind: &str, field: &str, before: &Value, now: &Value) -> Option<Line> {
    let mut files = Vec::new();
    collect(&folder.join("src"), 8, &mut files);
    files.sort();
    let mut best: Option<(i32, Line)> = None;
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        if !text.contains(field) && !text.contains(kind) {
            continue;
        }
        let name = file.strip_prefix(folder).unwrap_or(&file).iter().map(|part| part.to_string_lossy());
        let name = name.collect::<Vec<_>>().join("/");
        search(&text, kind, field, before, now, &mut |score, line, text, new| {
            if best.as_ref().is_none_or(|(old, _)| score > *old) {
                best = Some((score, Line { file: name.clone(), line, text: text.trim().into(), new }));
            }
        });
    }
    best.map(|(_, line)| line)
}

fn collect(folder: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = item.path();
        if path.is_dir() && depth > 0 {
            collect(&path, depth - 1, files);
        } else if path.extension().is_some_and(|ending| ending == "rs") && files.len() < MOST {
            files.push(path);
        }
    }
}

fn search(
    text: &str,
    kind: &str,
    field: &str,
    before: &Value,
    now: &Value,
    found: &mut dyn FnMut(i32, u32, &str, String),
) {
    // Depth of the braces, and at which one a value of the type was opened.
    let (mut depth, mut inside) = (0_i32, Vec::<i32>::new());
    let mut attribute: Option<(u32, &str)> = None;
    let mut test = false;
    for (i, line) in text.lines().enumerate() {
        let number = i as u32 + 1;
        let code = line.split("//").next().unwrap_or_default();
        test |= code.contains("#[cfg(test)]");
        let less = if test { 5 } else { 0 };
        let of_kind = word(code, kind).is_some();
        let in_kind = !inside.is_empty() || of_kind;
        if let Some(at) = word(code, field) {
            let rest = code[at + field.len()..].trim_start();
            let given = [":", "=", "("].iter().find_map(|sign| rest.strip_prefix(sign));
            // `fn speed(` and `a.speed == b` say nothing.
            let said = given.filter(|rest| !rest.starts_with('=') && !code[..at].trim_end().ends_with("fn"));
            if let Some(said) = said {
                let new = replaced(line, at + field.len(), before, now);
                let mut score = if new.is_some() { 6 } else { 1 };
                score += if in_kind { 3 } else { 0 };
                score -= less;
                // The definition of the field: its attribute can say the default.
                let is_type = said.trim_start().starts_with(|c: char| c.is_ascii_uppercase())
                    || ["f32", "f64", "bool", "u8", "u16", "u32", "u64", "i32", "i64", "usize"]
                        .iter()
                        .any(|kind| said.trim().trim_end_matches(',') == *kind);
                if is_type && new.is_none() {
                    // It says what the field is, and not what is in it.
                    score = 0;
                }
                match attribute.filter(|_| is_type && new.is_none()) {
                    Some((above, text)) => {
                        let at = text.find("default").unwrap_or(0);
                        let new = replaced(text, at, before, now);
                        let score = if new.is_some() { 5 } else { 1 } + if in_kind { 3 } else { 0 } - less;
                        found(score, above, text, new.unwrap_or_default());
                    }
                    None => found(score, number, line, new.unwrap_or_default()),
                }
            }
        } else if of_kind && !code.trim_start().starts_with("use ") {
            // At least where such a thing is made.
            let made = code.contains(&format!("{kind} {{")) || code.contains(&format!("{kind}::"));
            let made = made && !["struct ", "impl ", "for "].iter().any(|word| code.contains(word));
            found(if made { 0 } else { -3 } - less, number, line, String::new());
        }
        let trimmed = code.trim();
        if trimmed.starts_with("#[reflect(") && trimmed.contains("default") {
            attribute = Some((number, line));
        } else if !trimmed.is_empty() && !trimmed.starts_with("#[") {
            attribute = None;
        }
        for sign in code.chars() {
            match sign {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    inside.retain(|at| *at <= depth);
                }
                _ => {}
            }
        }
        if of_kind && code.trim_end().ends_with(['{', '(']) {
            inside.push(depth.max(1));
        }
    }
}

/// Where a name stands by itself.
fn word(text: &str, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let mut from = 0;
    while let Some(at) = text[from..].find(name).map(|at| at + from) {
        let end = at + name.len();
        if !text[..at].ends_with(part) && !text[end..].starts_with(part) {
            return Some(at);
        }
        from = end;
    }
    None
}

/// The line with the new numbers in place of the old ones, if these are there.
fn replaced(line: &str, from: usize, before: &Value, now: &Value) -> Option<String> {
    let (old, new) = match (numbers(before), numbers(now)) {
        (Some(old), Some(new)) if old.len() == new.len() => (old, new),
        _ => match (before.as_f64(), now.as_f64()) {
            (Some(old), Some(new)) => (vec![old], vec![new]),
            _ => {
                let (old, new) = (told(before), told(now));
                let at = word(&line[from..], &old)? + from;
                return Some(format!("{}{new}{}", &line[..at], &line[at + old.len()..]).trim().to_owned());
            }
        },
    };
    let mut out = line[..from].to_owned();
    let mut rest = &line[from..];
    for (old, new) in old.iter().zip(new) {
        let (start, end) = loop_numbers(rest).find(|(start, end)| {
            let text = rest[*start..*end].replace('_', "");
            text.parse::<f64>().is_ok_and(|n| same(&n.into(), &(*old).into()))
        })?;
        let text = &rest[start..end];
        let mut told = short(new);
        // `3.` stays a number with a point.
        if text.contains('.') && !told.contains('.') {
            told.push_str(if text.ends_with('.') { "." } else { ".0" });
        }
        out += &rest[..start];
        out += &told;
        rest = &rest[end..];
    }
    Some((out + rest).trim().to_owned())
}

/// Where numbers stand in a line of code. `Vec3` has none.
fn loop_numbers(text: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let bytes = text.as_bytes();
    let mut at = 0;
    std::iter::from_fn(move || {
        while at < bytes.len() {
            let begins =
                bytes[at].is_ascii_digit() || bytes[at] == b'-' && bytes.get(at + 1).is_some_and(u8::is_ascii_digit);
            if !begins || at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
                at += 1;
                continue;
            }
            let start = at;
            at += 1;
            while at < bytes.len() && (bytes[at].is_ascii_digit() || bytes[at] == b'_' || bytes[at] == b'.') {
                // `0..1` is no number.
                if bytes[at] == b'.' && bytes.get(at + 1) == Some(&b'.') {
                    break;
                }
                at += 1;
            }
            return Some((start, at));
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_reflect::json;

    const CODE: &str = "\
/// Runs.
#[derive(Reflect, Component)]
struct Legs {
    #[reflect(default = 4.0, min = 0)]
    speed: f32,
    jump: f32,
    side: Vec3,
}
struct Other { speed: f32 }
fn make(world: &mut World) {
    let other = Other { speed: 7.5 };
    let hero = world.spawn(\"hero\");
    world.with(hero, Legs {
        speed: 6.5, // Fast.
        jump: tall(3),
        side: Vec3::new(1., 0.0, -2.5),
    });
}
#[cfg(test)]
mod tests {
    const LEGS: Legs = Legs { speed: 6.5 };
}
";

    fn best(kind: &str, field: &str, before: Value, now: Value) -> (u32, String) {
        let mut best = (i32::MIN, 0, String::new());
        search(CODE, kind, field, &before, &now, &mut |score, line, _, new| {
            if score > best.0 {
                best = (score, line, new);
            }
        });
        (best.1, best.2)
    }

    #[test]
    fn the_line_that_says_a_value_is_found_and_told_with_the_new_one() {
        assert_eq!(best("Legs", "speed", json!(6.5), json!(8.0)), (14, "speed: 8.0, // Fast.".into()));
        assert_eq!(best("Legs", "speed", json!(4.0), json!(4.25)), (4, "#[reflect(default = 4.25, min = 0)]".into()));
        assert_eq!(best("Other", "speed", json!(7.5), json!(7)), (11, "let other = Other { speed: 7.0 };".into()));
        let side = best("Legs", "side", json!([1., 0., -2.5]), json!([1.5, 0., -3.]));
        assert_eq!(side, (16, "side: Vec3::new(1.5, 0.0, -3.0),".into()));
        // The value is computed, so only the place is known.
        assert_eq!(best("Legs", "jump", json!(3.75), json!(4)), (15, String::new()));
        // Nobody names the field: here such a thing is made.
        assert_eq!(best("Legs", "weight", json!(1), json!(2)), (13, String::new()));
    }
}
