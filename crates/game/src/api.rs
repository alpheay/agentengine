//! What the code of a game can call, as text for an agent who has not read the engine: `describe Step`.
//!
//! It is taken from the source itself, so it is never older than the code.
mod source;

use source::{functions, heads, inside, names, types};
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
            "game.rs" "bot.rs" "frame.rs" "controls.rs" "play.rs" "walking.rs" "walking/space.rs" "tuning.rs" "view.rs" "rig.rs"
            "sound/parts.rs" "look.rs" "player.rs" "pages.rs" "rumble.rs" "water.rs"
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
            "../../ui/src/widgets/value.rs" "../../ui/src/node.rs" "../../ui/src/theme.rs" "../../ui/src/icon.rs"
            "../../ui/src/input.rs" "../../ui/src/inspect.rs" "../../ui/src/text.rs"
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
    (
        "land::",
        sources!["../../land/src/grounds.rs" "../../land/src/field.rs" "../../land/src/decal.rs" "../../land/src/scatter.rs"],
    ),
    (
        "animation::",
        sources![
            "../../animation/src/animator.rs" "../../animation/src/attach.rs" "../../animation/src/body.rs"
            "../../animation/src/feet.rs"
        ],
    ),
    (
        "sprite::",
        sources![
            "../../sprite/src/sprite.rs" "../../sprite/src/light.rs" "../../sprite/src/shape.rs" "../../sprite/src/text.rs"
            "../../sprite/src/tilemap.rs" "../../sprite/src/camera.rs" "../../sprite/src/animation.rs"
            "../../sprite/src/sheet.rs"
        ],
    ),
    ("particles::", sources!["../../particles/src/emitter.rs" "../../particles/src/effect.rs"]),
    ("canvas::", sources!["../../canvas/src/lib.rs"]),
    ("motion::", sources!["motion.rs" "motion/answer.rs"]),
    ("critic::", sources!["critic.rs" "critic/lookdev.rs"]),
];

/// The flat ones have the same source, and another name outside.
const FLAT: &[&str] = &["Physics2", "Filter2", "Hit2", "Event2", "Touch2"];

/// What a game calls most, to begin with.
pub const NAMES: &str = "Game, Settings, Bindings, Start, Step, Sound, Frame, View, Eye, Rig, Gaze, Controls, Ui, Pages, Preferences, Rumble, Play, Bot, World, Entity, Transform, \
                         Random, Physics, Filter, Hit, Navigation, NavMesh, Walker, Animator, Vec3, Quat, Color";

/// The functions of a type, a trait or an enum with exactly this name, and its fields unless they are known.
pub fn one(name: &str, with_fields: bool) -> Option<String> {
    within("", name, with_fields)
}

/// The one of several with the same name that is meant by its module: `agentengine_game::sprite::Terrain`, or
/// `sprite::Terrain`.
pub fn at(path: &str) -> Option<String> {
    let (module, name) = path.rsplit_once("::")?;
    within(&format!("{module}::"), name, true)
}

/// The same in all modules that end so.
fn within(module: &str, name: &str, with_fields: bool) -> Option<String> {
    let inside = if FLAT.contains(&name) { name.trim_end_matches('2') } else { name };
    let mut out = String::new();
    for (path, files) in PARTS {
        let is_flat = files.iter().any(|file| file.contains("struct Body2"));
        if (inside != name) != is_flat && FLAT.iter().any(|flat| flat.trim_end_matches('2') == inside) {
            continue;
        }
        if !format!("agentengine_game::{path}").ends_with(module) {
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
        let _ = writeln!(
            out,
            "// In code: agentengine_game::{path}{name}{}",
            if in_prelude(path, name) { ", in the prelude" } else { "" }
        );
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
    if name == "Ui" && !out.is_empty() {
        out.push_str("// With the prelude also these:\n");
        out += &one("Pages", true).unwrap_or_default();
    }
    let out = out.trim_end();
    (!out.is_empty()).then(|| format!("{out}\n"))
}

/// `path` says which of two with this name it is.
fn in_prelude(path: &str, name: &str) -> bool {
    let prelude = include_str!("lib.rs").split_once("pub mod prelude {").and_then(|(_, rest)| rest.split_once("\n}"));
    let part = path.trim_end_matches("::");
    let has = |line: &str| names(line, name) && (part.is_empty() || line.contains(part));
    prelude.is_some_and(|(all, _)| all.split(';').any(has))
}

/// Everything in the code that has this name, whatever its case: types, and the fields and functions of others.
pub fn called(about: &str) -> Vec<String> {
    let same = |name: &str| name.eq_ignore_ascii_case(about) || name.replace('_', "").eq_ignore_ascii_case(about);
    let (mut kinds, mut parts) = (Vec::new(), Vec::new());
    for (path, files) in PARTS {
        for file in *files {
            for (name, _) in types(file) {
                if same(name) {
                    kinds.push(format!("agentengine_game::{path}{name}"));
                }
                let own = inside(file, name).into_iter().filter(|(part, _)| same(part));
                parts.extend(own.map(|(part, _)| format!("{name}::{part}")));
            }
        }
    }
    kinds.extend(parts);
    let mut known = std::collections::BTreeSet::new();
    kinds.retain(|name| known.insert(name.clone()));
    kinds
}

/// Fields and functions of this name with their types, for somebody who does not know whose they are.
pub fn member(name: &str) -> Option<String> {
    let files = PARTS.iter().flat_map(|(_, files)| files.iter());
    let mut types: Vec<&str> = files.flat_map(|file| types(file)).map(|(name, _)| name).collect();
    types.sort_unstable();
    types.dedup();
    let own = [format!("pub {name}:"), format!("pub fn {name}("), format!("pub fn {name}<"), format!("fn {name}(")];
    let mut out = String::new();
    for kind in types {
        let Some(text) = one(kind, true) else { continue };
        let mut comment: Vec<&str> = Vec::new();
        for line in text.lines() {
            let text = line.trim_start();
            if text.starts_with("///") {
                comment.push(line);
                continue;
            }
            if own.iter().any(|own| text.starts_with(own)) {
                let _ = writeln!(out, "// In code, of `{kind}`:");
                comment.iter().chain([&line]).for_each(|line| {
                    let _ = writeln!(out, "{line}");
                });
            }
            comment.clear();
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Only the examples of a comment, which the description of the data leaves out.
fn example(what: &str) -> String {
    // Whether it is code of a game, between two fences.
    let mut inside: Option<bool> = None;
    let shown = |line: &&str| match line.strip_prefix("/// ```") {
        Some(_) if inside.is_some() => inside.take() == Some(true),
        Some(kind) => *inside.insert(matches!(kind, "" | "no_run")),
        None => inside == Some(true),
    };
    what.lines().filter(shown).collect::<Vec<_>>().join("\n")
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
        out.extend(heads(&lines[at + 1..], &["fn ", "const ", "type "]));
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
        let focus = member("quick_effects").unwrap();
        assert!(focus.contains("of `Settings`") && focus.contains("pub quick_effects: bool"), "{focus}");
        assert!(one("Clip", true).unwrap().contains("sprite::Clip\n") && in_prelude("sprite::", "Ambient2"));
        let clips = called("clip");
        assert!(clips.contains(&"agentengine_game::sprite::Clip".into()), "{clips:?}");
        assert!(clips.contains(&"SpriteAnimation::clip".into()), "{clips:?}");
        // The land in space has the same name.
        let tiles = at("agentengine_game::sprite::Terrain").unwrap();
        assert!(
            tiles.starts_with("// In code: agentengine_game::sprite::Terrain") && !tiles.contains("land::"),
            "{tiles}"
        );
        assert_eq!(at("sprite::Terrain"), Some(tiles));
        assert!(at("agentengine_game::Step").is_some() && at("sprite::Step").is_none());
        assert!(member("decal").unwrap().contains("of `Step`") && member("nothing").is_none());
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
            space.starts_with("// In code: agentengine_game::physics::Filter, in the prelude\n")
                && space.contains("pub fn on(layers"),
            "{space}"
        );
        assert!(one("Physics", true).unwrap().contains("pub fn ray(&self"));
        assert_eq!(space.matches("pub fn on(").count(), 1);
        assert_eq!(one("Filter2", true).is_some(), cfg!(feature = "physics-flat"));
    }
}
