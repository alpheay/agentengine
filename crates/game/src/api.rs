//! What the code of a game can call, as text for an agent who has not read the engine: `describe Step`.
//!
//! It is taken from the source itself, so it is never older than the code.
use std::fmt::Write;

/// Where the types of a game come from: the path that a game writes, and the files.
type Part = (&'static str, &'static [&'static str]);

macro_rules! sources {
    ($($file:literal)*) => { &[$(include_str!($file)),*] };
}

const PARTS: &[Part] = &[
    (
        "",
        sources![
            "game.rs" "frame.rs" "controls.rs" "play.rs" "walking.rs" "walking/space.rs" "tuning.rs" "view.rs"
            "sound/parts.rs"
        ],
    ),
    (
        "",
        sources![
            "../../world/src/lib.rs" "../../world/src/reflect.rs" "../../world/src/types.rs"
            "../../world/src/random.rs" "../../world/src/transform.rs" "../../world/src/entity.rs"
        ],
    ),
    (
        "",
        sources![
            "../../core/src/math/vector.rs" "../../core/src/math/quat.rs" "../../core/src/math/color.rs"
            "../../core/src/math/rect.rs" "../../core/src/fault.rs"
        ],
    ),
    (
        "ui::",
        sources![
            "../../ui/src/ui.rs" "../../ui/src/build.rs" "../../ui/src/paint.rs" "../../ui/src/response.rs"
            "../../ui/src/widgets/choice.rs" "../../ui/src/widgets/radial.rs" "../../ui/src/widgets/list.rs"
            "../../ui/src/widgets/overlay.rs" "../../ui/src/widgets/field.rs" "../../ui/src/widgets/show.rs"
            "../../ui/src/widgets/value.rs"
        ],
    ),
    #[cfg(feature = "physics")]
    (
        "physics::",
        sources![
            "../../physics/src/shared/ask.rs" "../../physics/src/shared/push.rs"
            "../../physics/src/shared/events.rs" "../../physics/src/shared/physics.rs"
            "../../physics/src/shared/joints.rs" "../../physics/src/shared/sync.rs"
            "../../physics/src/shared/walk.rs" "../../physics/src/shared/look.rs"
            "../../physics/src/shared/posts.rs" "../../physics/src/space/scenery.rs"
            "../../physics/src/space/parts.rs" "../../physics/src/common.rs"
        ],
    ),
    #[cfg(feature = "physics-flat")]
    (
        "physics::",
        sources![
            "../../physics/src/shared/ask.rs" "../../physics/src/shared/push.rs"
            "../../physics/src/shared/events.rs" "../../physics/src/shared/physics.rs"
            "../../physics/src/shared/joints.rs" "../../physics/src/shared/sync.rs"
            "../../physics/src/shared/walk.rs" "../../physics/src/shared/look.rs"
            "../../physics/src/shared/posts.rs" "../../physics/src/flat/scenery.rs"
            "../../physics/src/flat/parts.rs" "../../physics/src/common.rs"
        ],
    ),
    (
        "nav::",
        sources![
            "../../nav/src/ground.rs" "../../nav/src/mesh.rs" "../../nav/src/grid.rs" "../../nav/src/walker.rs"
            "../../nav/src/navigate.rs"
        ],
    ),
    ("animation::", sources!["../../animation/src/animator.rs" "../../animation/src/attach.rs"]),
];

/// The flat ones have the same source, and another name outside.
const FLAT: &[&str] = &["Physics2", "Filter2", "Hit2", "Event2", "Touch2"];

/// What a game calls most, to begin with.
pub const NAMES: &str = "Game, Settings, Bindings, Start, Step, Sound, Frame, View, Controls, Ui, Play, World, Entity, Transform, \
                         Random, Physics, Filter, Hit, Navigation, NavMesh, Walker, Animator, Vec3, Quat, Color";

/// The functions of a type, a trait or an enum with exactly this name, and its fields unless they are known.
pub fn one(name: &str, with_fields: bool) -> Option<String> {
    let inside = if FLAT.contains(&name) { name.trim_end_matches('2') } else { name };
    let mut out = String::new();
    for (path, files) in PARTS {
        let is_flat = files.iter().any(|file| file.contains("struct Body2"));
        if (inside != name) != is_flat && FLAT.iter().any(|flat| flat.trim_end_matches('2') == inside) {
            continue;
        }
        // A macro makes the vectors, so only their functions can be read.
        let what = files.iter().find_map(|file| definition(file, inside));
        // One block for all that have the same head.
        let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
        for (head, found) in files.iter().flat_map(|file| functions(file, inside)) {
            match blocks.iter_mut().find(|(other, _)| *other == head) {
                Some((_, all)) => all.extend(found),
                None => blocks.push((head, found)),
            }
        }
        if what.is_none() && blocks.is_empty() {
            continue;
        }
        let _ = writeln!(out, "// In code: agentengine_game::{path}{name}");
        if let Some(what) = what {
            let what = if with_fields { what.replacen(inside, name, 1) } else { example(&what) };
            out.push_str(&what);
            out.push_str(if what.is_empty() { "" } else { "\n" });
        }
        let uses = |word: &str| blocks.iter().flat_map(|(_, all)| all).any(|line| names(line, word));
        if *path == "physics::" && (uses("Point") || uses("Place")) {
            let [point, spin, place] =
                if is_flat { ["Vec2", "f32", "Transform2"] } else { ["Vec3", "Vec3", "Transform"] };
            let _ = writeln!(out, "// Point is {point}, Spin is {spin} in degrees, Place is {place}.");
        }
        for (head, found) in blocks {
            let _ = writeln!(out, "{head}\n{}\n}}", found.join("\n"));
        }
    }
    let out = out.trim_end();
    (!out.is_empty()).then(|| format!("{out}\n"))
}

/// Only the examples of a comment, which the description of the data leaves out.
fn example(what: &str) -> String {
    let mut code = false;
    let shown = |line: &&str| {
        let fence = line.strip_prefix("/// ```");
        let begins = fence.is_some_and(|kind| !code && matches!(kind, "" | "no_run"));
        let ends = fence.is_some() && code;
        code = begins || code && !ends;
        code || ends
    };
    what.lines().filter(shown).collect::<Vec<_>>().join("\n")
}

/// Whether a line names this and not something longer.
fn names(line: &str, name: &str) -> bool {
    line.match_indices(name).any(|(i, _)| {
        let part = |c: char| c.is_alphanumeric() || c == '_';
        !line[..i].ends_with(part) && !line[i + name.len()..].starts_with(part)
    })
}

/// A type with its comment, without what is private.
fn definition(file: &str, name: &str) -> Option<String> {
    let lines: Vec<&str> = file.lines().collect();
    let begins = |line: &str| {
        ["pub struct ", "pub enum ", "pub trait "].iter().any(|kind| {
            line.strip_prefix(kind).is_some_and(|rest| {
                let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
                &rest[..end] == name
            })
        })
    };
    let at = lines.iter().position(|line| begins(line))?;
    let above = lines[..at].iter().rposition(|line| !line.starts_with("///") && !line.starts_with("#["));
    let comment = lines[above.map_or(0, |i| i + 1)..at].iter().filter(|line| line.starts_with("///"));
    let mut out: Vec<String> = comment.map(|line| (*line).to_owned()).collect();
    let head = lines[at];
    out.push(head.to_owned());
    if head.starts_with("pub trait") {
        out.extend(members(&lines[at + 1..], &["fn ", "const ", "type "]));
        out.push("}".into());
    } else if !head.ends_with(['}', ';']) {
        let mut pending = Vec::new();
        let is_enum = head.starts_with("pub enum");
        for line in lines[at + 1..].iter().take_while(|line| **line != "}") {
            let text = line.trim_start();
            if text.starts_with("///") {
                pending.push((*line).to_owned());
            } else if !text.starts_with("#[") {
                if is_enum || text.starts_with("pub ") {
                    out.append(&mut pending);
                    out.push((*line).to_owned());
                }
                pending.clear();
            }
        }
        out.push("}".into());
    }
    Some(out.join("\n"))
}

/// The public functions of a type in a file, each with its comment, below the head of their block.
fn functions(file: &str, name: &str) -> Vec<(String, Vec<String>)> {
    let lines: Vec<&str> = file.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let is_own = line.starts_with("impl") && line.ends_with('{') && !line.contains(" for ") && names(line, name);
        if is_own {
            let found = members(&lines[i + 1..], &["pub fn ", "pub const "]);
            if !found.is_empty() {
                out.push(((*line).to_owned(), found));
            }
        }
    }
    out
}

/// The first paragraph of the comment and the head of everything up to the end of a block that begins so.
fn members(lines: &[&str], begins: &[&str]) -> Vec<String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_that_is_named_is_found() {
        for name in
            NAMES.split(", ").filter(|name| cfg!(feature = "physics") || !["Physics", "Filter", "Hit"].contains(name))
        {
            let text = one(name, true).unwrap_or_else(|| panic!("{name} is not in the sources"));
            assert!(text.contains(name) && !text.contains("pub(crate)"), "{text}");
        }
        assert_eq!(one("Stepp", true), None);
    }

    #[test]
    fn functions_come_with_their_comment_and_without_their_body() {
        let text = one("Step", true).unwrap();
        for part in [
            "/// One tick of a game.",
            "    pub tick: Tick,",
            "    /// Make an entity from `assets/prefabs/<prefab>.toml`, for example",
            "    pub fn spawn(&mut self, world: &mut World, prefab: &str, name: &str, changes: impl Into<Changes>) -> Option<Entity>",
            "    pub fn silence(&mut self)",
        ] {
            assert!(text.contains(part), "`{part}` is not in\n{text}");
        }
        assert!(!text.contains("self.told"), "{text}");
        let game = one("Game", true).unwrap();
        assert!(game.contains("fn step(&mut self, step: &mut Step<Self::Command>)"), "{game}");
    }

    #[cfg(feature = "physics")]
    #[test]
    fn a_type_in_space_and_the_flat_one_are_not_mixed_up() {
        let space = one("Filter", true).unwrap();
        assert!(
            space.starts_with("// In code: agentengine_game::physics::Filter\n") && space.contains("pub fn on(layers"),
            "{space}"
        );
        assert!(one("Physics", true).unwrap().contains("pub fn ray(&self"));
        assert_eq!(space.matches("pub fn on(").count(), 1);
        assert_eq!(one("Filter2", true).is_some(), cfg!(feature = "physics-flat"));
    }
}
