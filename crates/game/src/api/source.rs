//! Reads the source of Rust far enough to tell what a type has. The tool uses this file too, for games that do not run.
use std::collections::BTreeMap;

/// Whether a line names this and not something longer.
pub fn names(line: &str, name: &str) -> bool {
    line.match_indices(name).any(|(i, _)| {
        let part = |c: char| c.is_alphanumeric() || c == '_';
        !line[..i].ends_with(part) && !line[i + name.len()..].starts_with(part)
    })
}

/// The public functions of a type in a file, each with its comment, below the head of their block.
pub fn functions(file: &str, name: &str) -> Vec<(String, Vec<String>)> {
    let lines: Vec<&str> = file.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let is_own = line.starts_with("impl") && line.ends_with('{') && !line.contains(" for ") && names(line, name);
        if is_own {
            let found = heads(&lines[i + 1..], &["pub fn ", "pub const "]);
            if !found.is_empty() {
                out.push(((*line).to_owned(), found));
            }
        }
    }
    out
}

/// The first paragraph of the comment and the head of everything up to the end of a block that begins so.
pub fn heads(lines: &[&str], begins: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut comment: Vec<&str> = Vec::new();
    let mut block = lines.iter().take_while(|line| **line != "}");
    while let Some(line) = block.next() {
        let Some(text) = line.strip_prefix("    ").filter(|text| !text.starts_with(' ')) else {
            // Within a function.
            comment.clear();
            continue;
        };
        if text.starts_with("///") {
            comment.push(text);
        } else if text.starts_with("#[") {
        } else if begins.iter().any(|begin| text.starts_with(begin)) {
            let mut head = text.to_owned();
            while !head.ends_with(['{', ';', '}']) {
                let Some(more) = block.next() else { break };
                let more = more.trim();
                let space = !head.ends_with('(') && !more.starts_with(')') && !more.starts_with('.');
                if space {
                    head.push(' ');
                }
                head.push_str(more);
            }
            // What it does is not of interest, a value is.
            let cut = if text.contains("fn ") { head.find(" {").unwrap_or(head.len()) } else { head.len() };
            let head = head[..cut].trim_end_matches(';').replace(",)", ")");
            let first = comment.iter().take_while(|line| line.trim() != "///");
            out.extend(first.map(|line| format!("    {line}")));
            out.push(format!("    {head}"));
            comment.clear();
        } else {
            comment.clear();
        }
    }
    out
}

/// The public types of a file: the name, and the attributes above it.
pub fn types(file: &str) -> Vec<(&str, String)> {
    let lines: Vec<&str> = file.lines().collect();
    let kinds = ["pub struct ", "pub enum ", "pub trait "];
    let part = |c: char| !c.is_alphanumeric() && c != '_';
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let Some(name) = kinds.iter().find_map(|kind| line.strip_prefix(kind)?.split(part).next()) else { continue };
        let above = lines[..i].iter().rev().take_while(|line| line.starts_with("#[") || line.starts_with("///"));
        let above: Vec<&str> = above.filter(|line| line.starts_with("#[")).copied().collect();
        out.push((name, above.join("\n")));
    }
    out
}

/// What the fields of a type are at first, as its `Default` says it.
pub fn defaults(file: &str, name: &str) -> BTreeMap<String, String> {
    let head = format!("impl Default for {name} {{");
    let block: Vec<&str> =
        file.lines().skip_while(|line| *line != head).skip(1).take_while(|line| *line != "}").map(str::trim).collect();
    let pair = |text: &str| {
        let (field, value) = text.split_once(": ")?;
        let is_name = !field.is_empty() && field.chars().all(|c| c.is_alphanumeric() || c == '_');
        is_name.then(|| (field.to_owned(), value.trim_end_matches(',').to_owned()))
    };
    let short = block.iter().find_map(|line| line.strip_prefix("Self { ")?.strip_suffix(" }"));
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    match short {
        // Only commas between fields count, and none within `vec3(0., 1., 0.)`.
        Some(all) => {
            let mut depth = 0;
            let split = |c: char| {
                depth += i32::from("([{".contains(c)) - i32::from(")]}".contains(c));
                c == ',' && depth == 0
            };
            out.extend(all.split(split).filter_map(|text| pair(text.trim())));
        }
        None => {
            let mut depth = 0;
            for line in block.iter().skip_while(|line| **line != "Self {").skip(1) {
                if depth == 0
                    && let Some((field, value)) = pair(line)
                {
                    let whole = line.ends_with(',');
                    out.insert(field, if whole { value } else { format!("{value} ..") });
                }
                let count = |all: &str| line.chars().filter(|c| all.contains(*c)).count() as i32;
                depth += count("([{") - count(")]}");
            }
        }
    }
    out
}

/// A type as data: its comment and its public fields or variants, each with its limits and with what it is at first.
pub fn data(file: &str, name: &str) -> Option<String> {
    let known = defaults(file, name);
    let lines: Vec<&str> = file.lines().collect();
    let begins = |line: &str| {
        ["pub struct ", "pub enum "].iter().any(|kind| {
            line.strip_prefix(kind).is_some_and(|rest| {
                rest.strip_prefix(name).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
            })
        })
    };
    let at = lines.iter().position(|line| begins(line))?;
    let above = lines[..at].iter().rposition(|line| !line.starts_with("///") && !line.starts_with("#["));
    let mut out: Vec<String> = lines[above.map_or(0, |i| i + 1)..at]
        .iter()
        .filter(|line| line.starts_with("///"))
        .map(|line| (*line).to_owned())
        .collect();
    out.push(lines[at].to_owned());
    if lines[at].ends_with(['}', ';']) {
        return Some(out.join("\n"));
    }
    let is_enum = lines[at].starts_with("pub enum");
    let (mut comment, mut about, mut other) = (Vec::new(), Vec::new(), None);
    for line in lines[at + 1..].iter().take_while(|line| **line != "}") {
        let text = line.trim_start();
        // What is deeper belongs to a variant.
        let deep = line.len() - text.len() > 4;
        if text.starts_with("///") {
            comment.push((*line).to_owned());
        } else if let Some(inside) = text.strip_prefix("#[reflect(").and_then(|text| text.strip_suffix(")]")) {
            about.extend(limits(inside));
            other = value(inside, "also").and_then(|also| other_way(file, &also));
        } else if text == "#[default]" {
            about.push("at first".to_owned());
        } else if !text.is_empty() && !text.starts_with("#[") {
            if is_enum || text.starts_with("pub ") {
                out.append(&mut comment);
                let field = text.trim_start_matches("pub ").split(':').next().unwrap_or_default();
                let value = known.get(field).filter(|_| !is_enum && !deep).map(|value| format!("= {value}"));
                let notes: Vec<String> = about.drain(..).chain(value).collect();
                let notes = if notes.is_empty() { String::new() } else { format!(" // {}", notes.join(", ")) };
                out.push(format!("{line}{notes}"));
                out.extend(other.take().into_iter().flatten().map(|line| format!("    {}", line.replace("$", field))));
            }
            comment.clear();
            about.clear();
        }
    }
    out.push("}".into());
    Some(out.join("\n"))
}

/// The lines of the fields, variants and functions of a type, each with its comment above it.
pub fn inside(file: &str, name: &str) -> Vec<(String, Vec<String>)> {
    let text = data(file, name).unwrap_or_default();
    let fields = text.lines().skip_while(|line| !line.starts_with("pub ")).skip(1).map(str::to_owned);
    let functions = functions(file, name).into_iter().flat_map(|(_, found)| found);
    let (mut out, mut lines) = (Vec::new(), Vec::new());
    // A variant with fields can have a line for each.
    let (mut variant, mut depth) = (None::<String>, 0);
    for line in fields.chain(functions) {
        let head = line.trim_start();
        let is_comment = head.starts_with("///");
        let code = if is_comment { "" } else { head.split(" // ").next().unwrap_or(head) };
        depth += code.matches(['{', '(']).count() as i32 - code.matches(['}', ')']).count() as i32;
        let head = head.trim_start_matches("pub ").trim_start_matches("const ").trim_start_matches("fn ");
        let end = head.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(head.len());
        let own = head[..end].to_owned();
        lines.push(line);
        if !is_comment {
            let own = variant.take().unwrap_or(own);
            if depth > 0 {
                variant = Some(own);
                continue;
            }
            depth = 0;
            let lines = std::mem::take(&mut lines);
            out.extend((!own.is_empty()).then_some((own, lines)));
        }
    }
    out
}

/// What stands behind `key = ` in an attribute.
fn value(inside: &str, key: &str) -> Option<String> {
    let mut parts = inside.split(',');
    parts.find_map(|part| part.trim().strip_prefix(key)?.trim_start().strip_prefix("= ").map(str::to_owned))
}

/// Another way to write a field, `const LENS: Also = Also { .. }`: its comment and its line, with a `$` for the field.
fn other_way(file: &str, name: &str) -> Option<Vec<String>> {
    let (_, block) = file.split_once(&format!("const {name}: Also = Also {{"))?;
    let (block, _) = block.split_once("\n};")?;
    let text = |key: &str| Some(block.split_once(&format!(" {key}: \""))?.1.split_once('"')?.0);
    let number = |key: &str| Some(block.split_once(&format!(" {key}: "))?.1.split_once(',')?.0.trim_end_matches('.'));
    // A text over several lines, as Rust writes it.
    let doc: String = text("doc")?.split("\\\n").map(str::trim_start).collect();
    let mut out: Vec<String> = doc.split("\\n").map(|line| format!("/// {line}")).collect();
    let (key, min, max) = (text("key")?, number("min")?, number("max")?);
    out.push(format!("pub {key}: number, // {min} to {max}, instead of `$`"));
    Some(out)
}

/// `min = 0, max = 90` in words.
fn limits(inside: &str) -> Option<String> {
    let value = |key: &str| value(inside, key);
    match (value("min"), value("max")) {
        (Some(least), Some(most)) => Some(format!("{least} to {most}")),
        (Some(least), None) => Some(format!("at least {least}")),
        (None, Some(most)) => Some(format!("at most {most}")),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"
/// Bites.
#[derive(Clone, Component)]
#[reflect(default)]
pub struct Wolf {
    /// How far it sees.
    #[reflect(min = 0, max = 90)]
    pub sight: f32,
    #[reflect(min = 1)]
    pub legs: u32,
    pub place: Vec3,
    hidden: bool,
}

impl Default for Wolf {
    fn default() -> Self {
        Self {
            sight: 7.,
            legs: 4,
            place: Vec3::new(0., 1., 0.),
            hidden: false,
        }
    }
}

pub enum Mood {
    #[default]
    Calm,
    /// Runs.
    Wild { speed: f32 },
    /// Waits.
    Lurks {
        /// Whom it wants.
        prey: String,
        near: f32,
    },
}
"#;

    #[test]
    fn a_type_comes_with_its_limits_and_what_it_is_at_first() {
        let text = data(FILE, "Wolf").unwrap();
        let wanted = "/// Bites.\npub struct Wolf {\n    /// How far it sees.\n    pub sight: f32, // 0 to 90, = 7.\n    \
                      pub legs: u32, // at least 1, = 4\n    pub place: Vec3, // = Vec3::new(0., 1., 0.)\n}";
        assert_eq!(text, wanted);
        let other = "\nconst PACES: Also = Also {\n    key: \"paces\",\n    doc: \"In paces: \\\n          2 are near.\",\n    \
                     min: 0.5,\n    max: 90.,\n};\n";
        let two = FILE.replace("max = 90", "max = 90, also = PACES") + other;
        let line =
            "0 to 90, = 7.\n    /// In paces: 2 are near.\n    pub paces: number, // 0.5 to 90, instead of `sight`\n";
        assert!(data(&two, "Wolf").unwrap().contains(line), "{}", data(&two, "Wolf").unwrap());
        let mood = data(FILE, "Mood").unwrap();
        assert!(mood.contains("Calm, // at first\n    /// Runs.\n    Wild { speed: f32 },"), "{mood}");
        let all = inside(FILE, "Mood");
        assert_eq!(all.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["Calm", "Wild", "Lurks"]);
        assert!(all[2].1.len() == 6 && all[2].1[5] == "    },", "{all:?}");
        assert_eq!(data(FILE, "Wol"), None);
        let all: Vec<&str> = types(FILE).into_iter().map(|(name, _)| name).collect();
        assert_eq!(all, ["Wolf", "Mood"]);
        assert!(types(FILE)[0].1.contains("Component"));
        let short =
            "impl Default for A {\n    fn default() -> Self {\n        Self { at: vec2(1., 2.), b: 3 }\n    }\n}";
        assert_eq!(defaults(short, "A").into_values().collect::<Vec<_>>(), ["vec2(1., 2.)", "3"]);
    }
}
