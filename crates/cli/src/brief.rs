//! The first answer of `describe`: each part in one line, with what is said about it first. `--all` has every word, and
//! `describe Step sound` all of one part.
//!
//! It shortens the text itself, because a running game and the source of the engine (`told.rs`) write it in much the same
//! way: comments, then `Name {`, `Name = one of` or a head of Rust, and the parts four spaces further in.

use crate::out::Context;
use crate::problem::{Problem, Result};

/// The width of a line, and of one in a type with many parts.
const WIDE: usize = 124;
const NARROW: usize = 92;
const MANY: usize = 24;
/// So many types that a type names are told too, in one line each.
const NAMED: usize = 8;
/// Pages are written to be read, and these need no other form.
const PAGES: [&str; 18] = [
    "scenes",
    "assets",
    "keys",
    "code",
    "playtest",
    "dials",
    "surfaces",
    "sheets",
    "effects",
    "graphs",
    "music",
    "profile",
    "decals",
    "materials",
    "land",
    "landscape",
    "fonts",
    "state",
];

/// A field, a function or one of several values.
#[derive(Debug, Default)]
struct Part {
    about: String,
    code: String,
}

#[derive(Debug, Default)]
struct Block {
    about: String,
    name: String,
    /// As it is written: `Character {`, `impl Animator {`.
    head: String,
    parts: Vec<Part>,
}

impl Block {
    fn is_one_of(&self) -> bool {
        self.head.ends_with("= one of") || self.head.starts_with("pub enum")
    }
    fn is_code(&self) -> bool {
        self.head.starts_with("impl")
    }
}

/// `Step.sound`, `Step::sound` or `Step sound`: the type, and the part of it. The type can have its path, as in
/// `sprite::Terrain`.
pub fn split(about: &str) -> (&str, Option<&str>) {
    let modules = about.rmatch_indices("::").map(|(at, _)| at + 2);
    let own = modules
        .filter(|at| !about[..*at].contains(char::is_uppercase))
        .find(|at| about[*at..].starts_with(char::is_uppercase));
    let start = own.unwrap_or(0);
    let end = about[start..].find([' ', '.', ':']).map(|end| start + end).filter(|end| *end > 0);
    match end.map(|end| (&about[..end], about[end..].trim_matches([' ', '.', ':']))) {
        Some((name, part)) if !part.is_empty() => (name, Some(part)),
        _ => (about, None),
    }
}

/// What to show of what `describe` has said: one part, all with `--all`, or the short form.
pub fn told(context: &Context, text: Vec<String>, about: &str, one: Option<&str>) -> Result<Vec<String>> {
    let about = last(about);
    match one {
        Some(word) if about == "assets" => named(&text, word).ok_or_else(|| {
            Problem::no(format!("nothing in `describe assets` has `{word}` in its name"))
                .fix("`agentengine describe assets` lists all")
        }),
        Some(one) => part(&text, one).ok_or_else(|| {
            let fix = format!("`agentengine describe {about}` lists its parts");
            Problem::no(format!("`{about}` has no part `{one}`")).fix(fix)
        }),
        None if context.most == usize::MAX => Ok(text),
        None => Ok(describe(text, about)),
    }
}

/// Of the names in lists such as `Sounds: bell, step (on stone)` those that have to do with a word.
fn named(text: &[String], word: &str) -> Option<Vec<String>> {
    let word = word.to_lowercase();
    let mut out = Vec::new();
    for line in text {
        let Some((what, names)) = line.split_once(": ") else { continue };
        let mut deep = 0;
        let names = names.split(|c: char| {
            deep += i32::from(c == '(') - i32::from(c == ')');
            c == ',' && deep == 0
        });
        let found: Vec<&str> = names.map(str::trim).filter(|name| name.to_lowercase().contains(&word)).collect();
        if !found.is_empty() {
            out.push(format!("{what}: {}", found.join(", ")));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The short form.
fn describe(text: Vec<String>, about: &str) -> Vec<String> {
    if about.is_empty() {
        return overview(&text).unwrap_or(text);
    }
    if PAGES.contains(&about) && about != "state" {
        return text;
    }
    let (blocks, rest) = read(&text);
    let same = |name: &str| alike(name, about);
    let is_there = blocks.iter().any(|block| same(&block.name));
    let has = |block: &Block| block.parts.iter().any(|part| same(name(&part.code)));
    if blocks.is_empty() || !rest.is_empty() {
        return text;
    }
    let mut out = Vec::new();
    if !is_there && blocks.iter().any(has) {
        out.extend(text.iter().filter(|line| line.contains(" are called so: ")).cloned());
        for block in &blocks {
            for part in block.parts.iter().filter(|part| same(name(&part.code))) {
                out.push(line(&format!("{}: {}", block.name, part.code), &part.about, 2 * WIDE));
            }
        }
        let one = blocks.iter().find(|block| block.name != "Command" && has(block)).map_or("NAME", |block| &block.name);
        out.push(format!(
            "`describe {one}` tells of one, `--all` of each. How it is done: `recipes {about}`. Finished: `kits {about}`"
        ));
        return out;
    }
    let mut named = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        // The first is what was asked for, also when the component has another name than its type.
        if same(&block.name) || i == 0 || block.is_code() && block.name == blocks[0].name {
            shown(block, &mut out);
        } else {
            named.push(block);
        }
    }
    out.extend(named.iter().take(NAMED).map(|block| in_one(block)));
    if named.len() > NAMED {
        let names: Vec<&str> = named[NAMED..].iter().map(|block| block.name.as_str()).collect();
        out.push(format!("and {}", names.join(", ")));
    }
    // It says something only where something was left out.
    if text.join("\n").len() > out.join("\n").len() + 200 {
        let part = blocks[0].parts.last().map_or("NAME", |part| name(&part.code));
        out.push(format!("more: `describe {} {part}` tells all of one part, `--all` of each", blocks[0].name));
    }
    out
}

/// All that is said about one part of a type.
fn part(text: &[String], part: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for block in read(text).0 {
        for found in block.parts.iter().filter(|found| alike(name(&found.code), part)) {
            out.extend(wrapped(&found.about).into_iter().map(|line| format!("// {line}")));
            out.push(format!("{}: {}", block.name, found.code));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// What a game says about itself: its commands and its state in a line for each part, and names of the rest.
fn overview(text: &[String]) -> Option<Vec<String>> {
    let at = |head: &str| text.iter().position(|line| line.starts_with(head));
    let (state, parts) = (at("# State, and")?, at("# Components of")?);
    let mut out = vec!["`send` takes one of these commands:".to_owned()];
    let own = |text: &[String], all: bool, out: &mut Vec<String>| {
        let blocks = read(text).0;
        let Some(first) = blocks.first() else { return };
        out.extend(first.parts.iter().map(|part| format!("    {}", line(&part.code, &part.about, WIDE))));
        out.extend(blocks[1..].iter().filter(|_| all).take(NAMED).map(in_one));
    };
    own(&text[..state], true, &mut out);
    out.push("The state, for `state` and `set` with a path such as `world/player/transform/position/y`:".into());
    own(&text[state..parts], false, &mut out);
    let rest = text[parts..].iter().filter(|line| !line.trim().is_empty());
    out.extend(rest.map(|line| line.strip_prefix("# ").map_or_else(|| line.clone(), |head| format!("{head}:"))));
    Some(out)
}

/// The blocks of a text, and the lines that belong to none.
fn read(text: &[String]) -> (Vec<Block>, Vec<&str>) {
    let (mut blocks, mut rest): (Vec<Block>, Vec<&str>) = (Vec::new(), Vec::new());
    let (mut about, mut open, mut depth) = (String::new(), None::<Block>, 0_i32);
    let mut part = Part::default();
    for line in text {
        let bare = line.trim();
        if let Some(block) = &mut open {
            let inside = line.starts_with("    ");
            if inside && depth == 0 && bare.starts_with("//") {
                say(&mut part.about, bare);
                continue;
            }
            // What stands between the fields of a value is said with `--all`.
            if inside && bare.starts_with("//") {
                continue;
            }
            if inside {
                let comma =
                    !part.code.is_empty() && !part.code.ends_with(['{', '(', '[']) && !bare.starts_with(['}', ')']);
                part.code += if part.code.is_empty() {
                    ""
                } else if comma {
                    ", "
                } else {
                    " "
                };
                part.code += bare.trim_end_matches(',');
                depth += count(bare, '{') - count(bare, '}') + count(bare, '(') - count(bare, ')');
                if depth <= 0 {
                    depth = 0;
                    let done = std::mem::take(&mut part);
                    block.parts.push(Part { about: done.about, code: call(&done.code) });
                }
                continue;
            }
            blocks.extend(open.take());
            if bare == "}" {
                continue;
            }
        }
        if bare.is_empty() {
            // `// In code: ..` stands above what it is about, and says nothing about the next block.
            about.clear();
        } else if let Some(place) = bare.strip_prefix("// In ").filter(|_| !bare.contains("In code")) {
            open = Some(Block { name: last(place).to_owned(), head: "In".into(), ..Block::default() });
        } else if bare.starts_with("//") {
            let is_place = ["// In code", "// in code", "// the component", "// No game", "// The running"];
            if !is_place.iter().any(|start| bare.starts_with(start)) && !bare.contains(" are called so: ") {
                say(&mut about, bare);
            }
        } else if bare.ends_with('{') || bare.ends_with("= one of") {
            open = Some(Block {
                about: std::mem::take(&mut about),
                name: called(bare).to_owned(),
                head: bare.to_owned(),
                parts: Vec::new(),
            });
        } else if !bare.starts_with("tick ") {
            rest.push(line);
        }
    }
    blocks.extend(open);
    (blocks, rest)
}

fn say(all: &mut String, comment: &str) {
    let text = comment.trim_start_matches('/').trim();
    if !text.is_empty() {
        *all += if all.is_empty() { "" } else { " " };
        *all += text;
    }
}

fn count(text: &str, what: char) -> i32 {
    // A comment can have brackets of its own.
    text.split(" // ").next().unwrap_or(text).matches(what).count() as i32
}

/// The name in `pub struct Step<'a, C> {`, `impl<C> Step<'_, C> {` or `Character {`.
fn called(head: &str) -> &str {
    let mut rest = head.trim_start_matches("pub ");
    for word in ["struct ", "enum ", "trait ", "impl"] {
        rest = rest.strip_prefix(word).unwrap_or(rest);
    }
    if let Some((_, after)) = rest.strip_prefix('<').and_then(|rest| rest.split_once("> ")) {
        rest = after;
    }
    last(rest.trim().split([' ', '<', '{']).next().unwrap_or(rest))
}
fn last(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path)
}

/// The name of a part: of `walk: Vec3 = ..`, of `play("state", fade)`, of `{ walk: .. }` or of `"jump"`.
fn name(code: &str) -> &str {
    let start = code.trim_start_matches(['{', ' ', '"']);
    let end = start.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(start.len());
    &start[..end]
}

fn alike(a: &str, b: &str) -> bool {
    let plain = |text: &str| text.replace('_', "").to_lowercase();
    plain(a) == plain(b)
}

/// A field without what every field has, and a function as somebody calls it: `spawn(&mut world, "prefab", "name", ..)`.
fn call(code: &str) -> String {
    let code = code.trim_start_matches("pub ").replace(", // = ", " = ").replace(", // ", " // ");
    let Some((name, rest)) = code.strip_prefix("fn ").and_then(|rest| rest.split_once('(')) else {
        return code.replace("  ", " ");
    };
    let mut depth = 1;
    let end = rest.find(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        depth == 0
    });
    let (given, after) = rest.split_at(end.unwrap_or(rest.len()));
    let (mut given_parts, mut start, mut depth) = (Vec::new(), 0, 0);
    for (at, c) in given.char_indices() {
        depth += i32::from("(<[".contains(c)) - i32::from(")>]".contains(c));
        if c == ',' && depth == 0 {
            given_parts.push(&given[start..at]);
            start = at + 1;
        }
    }
    given_parts.push(&given[start..]);
    let one = |given: &str| {
        let given = given.trim();
        let Some((name, kind)) = given.split_once(": ") else {
            return (!given.is_empty() && !given.ends_with("self")).then(|| given.to_owned());
        };
        let (name, kind) = (name.trim_start_matches("mut "), &*short(kind));
        let bare = kind.trim_start_matches('&').trim_start_matches("mut ");
        let into = kind.strip_prefix("impl Into<").and_then(|kind| kind.strip_suffix('>'));
        Some(match kind {
            "&str" => format!("{name:?}"),
            "f32" | "f64" => name.to_owned(),
            _ if alike(bare.split('<').next().unwrap_or(bare), name) => kind.replace(bare, name),
            _ => format!("{name}: {}", into.unwrap_or(kind)),
        })
    };
    let given: Vec<String> = given_parts.into_iter().filter_map(one).collect();
    let after = after.trim_start_matches(')').trim_end_matches(" -> &mut Self").trim_end_matches(" -> Self");
    let (name, kind) = name.split_once('<').unwrap_or((name, ""));
    let (kind, given) = (kind.split([':', ',', '>']).next().unwrap_or_default(), given.join(", "));
    // Only one that the arguments do not tell has to be named: `world.get::<Door>(entity)`.
    let is_told = kind.is_empty() || given.split(|c: char| !c.is_alphanumeric()).any(|word| word == kind);
    let kind = if is_told { String::new() } else { format!("::<{kind}>") };
    format!("{name}{kind}({given}){}", short(after))
}

/// `Option<crate::land::Standing>` as `Option<Standing>`.
fn short(kind: &str) -> String {
    let mut parts: Vec<&str> = kind.split("::").collect();
    let last = parts.pop().unwrap_or_default();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    parts.into_iter().map(|part| part.trim_end_matches(word)).collect::<String>() + last
}

/// What is said first, without what explains it further.
fn first(about: &str) -> &str {
    let end = about.match_indices(". ").map(|(at, _)| at).find(|at| !about[..*at].ends_with([' ', '.']));
    about[..end.unwrap_or(about.len())].trim_end_matches('.')
}

fn line(code: &str, about: &str, most: usize) -> String {
    let code = code.trim_end();
    if about.is_empty() { clip(code, most) } else { clip(&format!("{code}  // {}", first(about)), most) }
}

pub fn clip(line: &str, most: usize) -> String {
    let Some((end, _)) = line.char_indices().nth(most) else { return line.to_owned() };
    let end = line[..end].rfind(' ').unwrap_or(end);
    format!("{} ..", line[..end].trim_end_matches([',', '.', ';', ':', ' ', '/']))
}

/// What was asked for: a line for each part. What the engine writes itself has only its name.
fn shown(block: &Block, out: &mut Vec<String>) {
    let two = first(&block.about).len();
    let more = first(block.about[two..].trim_start_matches(['.', ' ']));
    let about =
        if more.is_empty() { first(&block.about).to_owned() } else { format!("{}. {more}", first(&block.about)) };
    out.extend(wrapped(&about).into_iter().map(|line| format!("// {line}")));
    out.push(block.head.clone());
    let wide = if block.parts.len() > MANY { NARROW } else { WIDE };
    let theirs = |part: &&Part| ["Set by the ", "Written by "].iter().any(|word| part.about.contains(word));
    let (set, own): (Vec<&Part>, Vec<&Part>) = block.parts.iter().partition(theirs);
    out.extend(own.iter().map(|part| format!("    {}", line(&part.code, &part.about, wide))));
    if !set.is_empty() {
        let names: Vec<&str> = set.iter().map(|part| name(&part.code)).collect();
        out.push(format!("    // to read, set by the engine: {}", names.join(", ")));
    }
    if !block.is_one_of() {
        out.push("}".into());
    }
}

/// A type that another one names.
fn in_one(block: &Block) -> String {
    let codes = block.parts.iter().map(|part| part.code.as_str());
    let text = if block.is_one_of() {
        format!("{} = {}", block.name, codes.collect::<Vec<_>>().join(" | "))
    } else {
        format!("{} {{ {} }}", block.name, codes.collect::<Vec<_>>().join(", "))
    };
    clip(&text, 2 * WIDE)
}

fn wrapped(text: &str) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().filter(|line| line.len() + word.len() < WIDE - 8);
        match line {
            Some(line) if line.is_empty() => *line = word.to_owned(),
            Some(line) => *line = format!("{line} {word}"),
            None => lines.push(word.to_owned()),
        }
    }
    lines.retain(|line| !line.is_empty());
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }
    const WALKS: &str = "\
// In code 2 are called so: Character::jump, Sounds::jump

Command = one of
    // Walk during this tick. Up to 1.
    { walk: {
        x: number
        y: number
    } }
    // The key is down.
    \"jump\"

// Somebody who walks: up slopes. It moves by itself. Give it
// a `Collider`.
Character {
    // Jump with this speed, if it stands. It is 0
    // again afterwards.
    jump: number = 0.0
    // Whether it stands. Set by the physics.
    on_ground: bool = false
    goal: Goal or null
}

// In code: agentengine_game::Character, in the prelude
impl<C> Character<'_, C> {
    /// Say it. With a sound.
    pub fn say(&mut self, world: &mut World, name: &str, at: impl Into<Place>, loud: f32) -> &mut Self
}

Goal = one of
    { point: Vec3 }
    \"home\"";

    #[test]
    fn a_path_is_no_part() {
        for (about, name, part) in [
            ("Step", "Step", None),
            ("Step sound", "Step", Some("sound")),
            ("Step::sound", "Step", Some("sound")),
            ("world.at", "world", Some("at")),
            ("agentengine_game::sprite::Terrain", "agentengine_game::sprite::Terrain", None),
            ("sprite::Clip::fps", "sprite::Clip", Some("fps")),
            ("assets.bell", "assets", Some("bell")),
        ] {
            assert_eq!(split(about), (name, part), "{about}");
        }
    }

    #[test]
    fn assets_are_found_by_a_word() {
        let all = lines(
            "All that is there.\n\nSounds of `step.sound`: bell, step (on stone, or snow), doorbell\nModels: snowman",
        );
        assert_eq!(named(&all, "Bell").unwrap(), ["Sounds of `step.sound`: bell, doorbell"]);
        assert_eq!(
            named(&all, "snow").unwrap(),
            ["Sounds of `step.sound`: step (on stone, or snow)", "Models: snowman"]
        );
        assert_eq!(named(&all, "harp"), None);
    }

    #[test]
    fn a_type_has_a_line_for_each_part() {
        let text = describe(lines(WALKS), "character").join("\n");
        let wanted = "\
// Somebody who walks: up slopes. It moves by itself
Character {
    jump: number = 0.0  // Jump with this speed, if it stands
    goal: Goal or null
    // to read, set by the engine: on_ground
}
impl<C> Character<'_, C> {
    say(&mut world, \"name\", at: Place, loud)  // Say it
}
Goal = { point: Vec3 } | \"home\"";
        for line in wanted.lines() {
            assert!(text.lines().any(|own| own == line), "{line}\n--\n{text}");
        }
    }

    #[test]
    fn a_word_of_many_types_has_a_line_for_each() {
        let text = describe(lines(WALKS), "jump").join("\n");
        for line in [
            "Command: \"jump\"  // The key is down",
            "Character: jump: number = 0.0  // Jump with this speed, if it stands",
        ] {
            assert!(text.contains(line), "{text}");
        }
        assert!(!text.contains("walk:") && text.contains("recipes jump"), "{text}");
    }

    #[test]
    fn one_part_has_every_word() {
        assert_eq!(split("Step.sound"), ("Step", Some("sound")));
        assert_eq!(split("Step"), ("Step", None));
        let text = part(&lines(WALKS), "jump").unwrap().join("\n");
        assert!(
            text.ends_with(
                "// Jump with this speed, if it stands. It is 0 again afterwards.\nCharacter: jump: number = 0.0"
            ),
            "{text}"
        );
        assert!(part(&lines(WALKS), "fly").is_none());
    }
}
