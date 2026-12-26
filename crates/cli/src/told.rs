//! `describe` without a game that runs: what the engine, the pieces and the game say about themselves in their source.
//! The first build of a game takes minutes, and that is when somebody has the time to read.
use crate::closest::closest;
use crate::out::Context;
use crate::problem::{Problem, Result};
use crate::{brief, engine, kit};
use serde_json::json;
use source::{data, functions, inside, names, types};
use std::collections::BTreeSet;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "../../game/src/api/source.rs"]
mod source;

/// A file, and the path that a game writes before what is in it.
struct File {
    path: String,
    /// As somebody finds it.
    shown: String,
    text: String,
    /// The names that others see, unless it is a file of the game itself.
    seen: Option<String>,
}

/// Something with the name that was asked for.
struct Found<'a> {
    file: &'a File,
    name: &'a str,
    component: Option<String>,
}

/// What `describe` knows by itself, and where that is written: in a file of its own, or as a constant with the type that
/// such a file is, and its module where others have the same name.
const PAGES: [(&str, &str); 4] = [
    ("code", "docs/Interface.md"),
    ("playtest", "docs/Playtest.md"),
    ("dials", "docs/Tuning.md"),
    ("surfaces", "crates/game/Surfaces.md"),
];
const TOPICS: [(&str, &str, &str); 11] = [
    ("scenes", "GRAMMAR", ""),
    ("sheets", "SHEETS", "sprite::Sheet"),
    ("effects", "EFFECTS", "Effect"),
    ("graphs", "GRAPHS", "Graph"),
    ("music", "MUSIC", "Piece"),
    ("profile", "PROFILE", "Preferences"),
    ("probes", "PROBES", "Probes"),
    ("decals", "DECALS", "Decal"),
    ("materials", "MATERIALS", "Material"),
    ("land", "LAND", ""),
    ("lookdev", "EXAMPLE", "critic::Limits"),
];
/// Only the program knows these.
const RUNNING: [&str; 3] = ["commands", "assets", "keys"];
/// Everybody knows them, so nothing refers to them.
const PLAIN: [&str; 12] = [
    "Vec2",
    "Vec3",
    "Quat",
    "Color",
    "Entity",
    "Rect2",
    "Transform",
    "Transform2",
    "Transform3D",
    "Value",
    "Option",
    "Tick",
];

pub fn run(context: &mut Context, about: &str) -> Result<()> {
    tell(context, about, "No game runs: this is from the source. A running game also knows its commands and its state.")
}

/// What the running game does not know.
pub fn beside(context: &mut Context, about: &str) -> Result<()> {
    tell(context, about, "The running game does not know it, this is from the source.")
}

fn tell(context: &mut Context, about: &str, head: &str) -> Result<()> {
    let (about, part) = brief::split(about);
    let (engine, game) = engine::find(context)?;
    let root = game.ok().map(|game| game.root);
    let folder = &engine.folder;
    let page = PAGES.iter().find(|(name, _)| *name == about);
    let text = match page {
        Some((_, file)) => read(&folder.join(file))?,
        None if about == "fonts" => fonts(&read(&folder.join("crates/game/src/frame.rs"))?),
        None => {
            let files = files(folder, root.as_deref());
            match answer(folder, &files, about) {
                Some(text) => text,
                None => return Err(unknown(folder, &files, about)),
            }
        }
    };
    let lines = brief::told(context, text.trim_end().lines().map(str::to_owned).collect(), about, part)?;
    let lines = [format!("// {head}")].into_iter().chain(lines).collect();
    context.answer(lines, &json!({"about": about, "text": text}), "`--all` shows all");
    Ok(())
}

/// The fonts that are always there are constants, which no type leads to.
fn fonts(frame: &str) -> String {
    let own =
        frame.split_once("pub mod fonts {").and_then(|(_, rest)| rest.split_once("\n}")).map_or("", |(own, _)| own);
    format!(
        "// In code agentengine_game::fonts\npub mod fonts {{{own}\n}}\n// `frame.write(fonts::TITLE, \"Boo\", at, 60., Color::WHITE, \
         Align::Center)`, with `agentengine_game::canvas::Align`."
    )
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| Problem::file(path, &e))
}

/// The files of the crates that a game can name, by what `agentengine-game` says of them, and those of the game.
fn files(engine: &Path, game: Option<&Path>) -> Vec<File> {
    let crates = engine.join("crates");
    let root = fs::read_to_string(crates.join("game/src/lib.rs")).unwrap_or_default();
    let mut parts = vec![("game", String::new()), ("core", "math::".to_owned())];
    for line in root.lines() {
        if let Some((name, module)) = line.strip_prefix("pub use agentengine_").and_then(|rest| rest.split_once(" as "))
        {
            parts.push((name, format!("{}::", module.trim_end_matches(';'))));
        }
    }
    let mut out = Vec::new();
    for (name, module) in parts {
        let folder = crates.join(name).join("src");
        let seen = fs::read_to_string(folder.join("lib.rs")).unwrap_or_default();
        let mut paths = Vec::new();
        walk(&folder, &mut paths);
        for path in paths {
            let Ok(text) = fs::read_to_string(&path) else { continue };
            // `critic.rs` and `motion.rs` are modules of their own.
            let own = path.strip_prefix(&folder).ok().and_then(|path| path.to_str()).unwrap_or_default();
            let own = own.split(['/', '\\', '.']).next().unwrap_or_default();
            let is_open = name == "game" && seen.contains(&format!("\npub mod {own};"));
            let (path, seen) = if is_open { (format!("{own}::"), None) } else { (module.clone(), Some(seen.clone())) };
            out.push(File { path: format!("agentengine_game::{path}"), shown: String::new(), text, seen });
        }
    }
    if let Some(root) = game {
        let folder = root.join("src");
        let mut paths = Vec::new();
        walk(&folder, &mut paths);
        for path in paths {
            let (Ok(text), Ok(own)) = (fs::read_to_string(&path), path.strip_prefix(&folder)) else { continue };
            let own = own.with_extension("").to_string_lossy().replace(['/', '\\'], "::");
            let own = own.trim_end_matches("::mod");
            let path = if ["main", "lib"].contains(&own) { "crate::".into() } else { format!("crate::{own}::") };
            let shown = format!("src/{}.rs", own.replace("::", "/"));
            out.push(File { path, shown, text, seen: None });
        }
    }
    out
}

fn walk(folder: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> =
        fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if path.is_dir() {
            walk(&path, out);
        } else if name.ends_with(".rs") && !["tests.rs", "test.rs"].contains(&name.as_str()) {
            out.push(path);
        }
    }
}

/// All types that can be named from outside, in the order of the files.
fn all(files: &[File]) -> Vec<Found<'_>> {
    let mut out = Vec::new();
    for file in files {
        for (name, attributes) in types(&file.text) {
            // A crate shows what its first file names, or all of a module.
            let is_seen = file.seen.as_ref().is_none_or(|seen| {
                names(seen, name) || seen.lines().any(|line| line.starts_with("pub use") && line.ends_with("::*;"))
            });
            if is_seen {
                out.push(Found { file, name, component: component(name, &attributes) });
            }
        }
    }
    out
}

/// `sprite::Sheet` as `sprite::` and `Sheet`.
fn module(path: &str) -> (&str, &str) {
    path.split_at(path.rfind("::").map_or(0, |at| at + 2))
}

fn answer(engine: &Path, files: &[File], about: &str) -> Option<String> {
    let all = all(files);
    if about.is_empty() {
        return Some(overview(&all));
    }
    // Of two with the same name one is meant by its path, as the page of both writes it.
    let (module, about) = module(about);
    if let Some((_, name, kind)) = TOPICS.iter().find(|(topic, ..)| *topic == about) {
        let (module, kind) = self::module(kind);
        let file = match *name {
            "GRAMMAR" => "crates/scene/src/schema.rs",
            "EXAMPLE" => "crates/game/src/critic/lookdev.rs",
            _ => "crates/game/src/describe.rs",
        };
        let mut text = constant(&fs::read_to_string(engine.join(file)).ok()?, name)?;
        let holds =
            |file: &&File| file.path.ends_with(module) && types(&file.text).iter().any(|(name, _)| *name == kind);
        if let Some(file) = files.iter().find(holds) {
            let _ = write!(text, "\n{}", with_what_it_names(&all, &Found { file, name: kind, component: None }));
        } else if about == "scenes" {
            let _ = write!(text, "\nComponents: {}\n`describe NAME` tells of one.\n", components(&all, None));
        }
        if about == "lookdev" {
            let colors = fs::read_to_string(engine.join("crates/game/src/critic/lookdev/colors.rs")).ok()?;
            let name = |line: &str| Some(line.trim().strip_prefix("(\"")?.split_once("\", 0x")?.0.to_owned());
            let _ = writeln!(text, "\nColors: {}.", colors.lines().filter_map(name).collect::<Vec<_>>().join(", "));
        }
        return Some(text);
    }
    let same = |name: &str| name.eq_ignore_ascii_case(about) || name.replace('_', "").eq_ignore_ascii_case(about);
    let mut found: Vec<&Found<'_>> = all
        .iter()
        .filter(|one| one.file.path.ends_with(module))
        .filter(|one| same(one.name) || one.component.as_deref().is_some_and(same))
        .collect();
    // The component, which a scene can have, before what only the code knows.
    found.sort_by_key(|one| one.component.is_none());
    // `Step` is the type, and `step` can be a field or a function too.
    let exact = found.iter().any(|one| one.name == about);
    let parts = all
        .iter()
        .filter(|_| !exact)
        .flat_map(|one| inside(&one.file.text, one.name).into_iter().map(move |part| (one, part)));
    let inside: Vec<(String, &Found<'_>, String)> = parts
        .filter(|(_, (name, _))| same(name))
        .map(|(one, (name, lines))| (name, one, plain(&lines.join("\n"))))
        .collect();
    if found.is_empty() && inside.is_empty() {
        return None;
    }
    let mut out = String::new();
    let count = found.len() + inside.len();
    if count > 1 {
        let kinds = found.iter().map(|one| format!("{}{}", one.file.path, one.name));
        let parts = inside.iter().map(|(name, one, _)| format!("{}::{name}", one.name));
        let _ = writeln!(out, "// {count} are called so: {}\n", kinds.chain(parts).collect::<Vec<_>>().join(", "));
    }
    let blocks = found.iter().map(|one| with_what_it_names(&all, one));
    // Of whom only a part is called so.
    let parts = inside.iter().map(|(_, one, text)| format!("// In {}{}\n{text}\n", one.file.path, one.name));
    let few = if found.is_empty() { 12 } else { 4 };
    out.push_str(&blocks.chain(parts.take(few)).collect::<Vec<_>>().join("\n"));
    Some(out)
}

/// A type with its functions, and then those of its file that its fields name.
fn with_what_it_names(all: &[Found<'_>], first: &Found<'_>) -> String {
    let mut out = String::new();
    let mut wanted = vec![first];
    let mut next = 0;
    while let Some(one) = wanted.get(next).copied() {
        next += 1;
        let Some(text) = data(&one.file.text, one.name) else { break };
        let words: BTreeSet<&str> = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("///"))
            .flat_map(|line| line.split(|c: char| !c.is_alphanumeric() && c != '_'))
            .filter(|word| word.starts_with(char::is_uppercase) && !PLAIN.contains(word))
            .collect();
        for word in words {
            // Of two with this name the one that lies nearer is meant.
            let other = all.iter().filter(|other| other.name == word && other.file.path == one.file.path);
            let near = other.min_by_key(|other| !std::ptr::eq(other.file, one.file));
            if let Some(other) = near.filter(|other| wanted.iter().all(|known| known.name != other.name))
                && wanted.len() < 9
            {
                wanted.push(other);
            }
        }
        if next > 1 {
            out.push('\n');
        }
        let place = if one.file.shown.is_empty() { String::new() } else { format!(", in {}", one.file.shown) };
        let what = one.component.as_ref().map_or_else(String::new, |name| format!("the component `{name}`; "));
        let _ = writeln!(out, "// {what}in code {}{}{place}\n{}", one.file.path, one.name, plain(&text));
        if next == 1 {
            for (head, found) in all
                .iter()
                .filter(|other| other.file.path == one.file.path)
                .map(|other| other.file as *const File)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter_map(|file| all.iter().find(|other| std::ptr::eq(other.file, file)))
                .flat_map(|other| functions(&other.file.text, one.name))
            {
                let _ = writeln!(out, "{head}\n{}\n}}", plain(&found.join("\n")));
            }
        }
    }
    out
}

fn components(all: &[Found<'_>], of_game: Option<bool>) -> String {
    let own = |one: &&Found<'_>| of_game.is_none_or(|of_game| one.file.path.starts_with("crate::") == of_game);
    let names: BTreeSet<&str> = all.iter().filter(own).filter_map(|one| one.component.as_deref()).collect();
    names.into_iter().collect::<Vec<_>>().join(", ")
}

fn overview(all: &[Found<'_>]) -> String {
    let own = components(all, Some(true));
    let own = if own.is_empty() { String::new() } else { format!("Of the game and its pieces: {own}\n") };
    let topics = PAGES.iter().map(|(name, _)| *name).chain(TOPICS.iter().map(|(name, ..)| *name));
    let topics: Vec<String> = topics.map(|name| format!("`{name}`")).collect();
    format!(
        "# Components of the entities\n\n{own}Of the engine: {}\n\n`describe NAME` tells of one, or of a type of the code \
         such as `Step`, `Frame`, `World`, `Ui`.\nPages: {}.\nThese need a game that runs: `commands`, `assets`, `keys`.\n",
        components(all, Some(false)),
        topics.join(", ")
    )
}

fn unknown(engine: &Path, files: &[File], about: &str) -> Problem {
    if RUNNING.contains(&about) {
        return Problem::no(format!("only a game that runs can tell its `{about}`")).fix(
            "`agentengine run` starts it. Without one: `describe NAME` for a component or a type, `describe scenes`",
        );
    }
    // A piece that the game does not have yet.
    let same = |kit: &&kit::Kit| kit.short().replace('-', "").eq_ignore_ascii_case(&about.replace(['_', '-'], ""));
    if let Some(kit) = kit::all(&engine.join("kits")).0.iter().find(same) {
        return Problem::no(format!("the game has no `{about}` yet"))
            .fix(format!("it comes with a piece: `agentengine kits {0}`, `agentengine add {0}`", kit.name));
    }
    let all = all(files);
    let mut known: Vec<&str> =
        all.iter().flat_map(|one| [Some(one.name), one.component.as_deref()]).flatten().collect();
    known.extend(PAGES.iter().map(|(name, _)| *name).chain(TOPICS.iter().map(|(name, ..)| *name)));
    let near = closest(about, &known);
    let near = if near.starts_with("did you mean") { near } else { "`describe` lists the components".into() };
    Problem::no(format!("no component, type, field or function is called `{about}`"))
        .fix(format!("{near} A game that runs also knows its commands and its state"))
}

/// Without the links of the documentation: "see [`Sky`](crate::Sky)" becomes "see `Sky`".
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("[`") {
        out.push_str(&rest[..start]);
        let link = &rest[start + 1..];
        let Some(end) = link.find("`]") else { break };
        out.push_str(&link[..=end]);
        rest = &link[end + 2..];
        if let Some(address) = rest.strip_prefix('(')
            && let Some(end) = address.find(')')
        {
            // The address of a function has parentheses itself.
            rest = address[end + 1..].trim_start_matches(')');
        }
    }
    out + rest
}

/// `EnemyFlat` is the component `enemy_flat`, as the derive writes it.
fn snake(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (i, c) in letters.iter().enumerate() {
        let after_small = i > 0 && !letters[i - 1].is_uppercase() && letters[i - 1] != '_';
        let before_small = i > 0 && letters.get(i + 1).is_some_and(|next| next.is_lowercase());
        if c.is_uppercase() && (after_small || before_small) {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// The name of a type as a component of a scene, if it is one, by the attributes above it.
fn component(name: &str, attributes: &str) -> Option<String> {
    if let Some((_, rest)) = attributes.split_once("#[component(name = \"") {
        return rest.split('"').next().map(str::to_owned);
    }
    let is_one = attributes.lines().any(|line| line.starts_with("#[derive(") && names(line, "Component"));
    is_one.then(|| snake(name))
}

/// The text of a constant such as `const SHEETS: &str = "..";`.
fn constant(file: &str, name: &str) -> Option<String> {
    let text = file.split_once(&format!("const {name}: &str = "))?.1;
    if let Some(text) = text.strip_prefix('r') {
        let marks = text.len() - text.trim_start_matches('#').len();
        let (open, close) = (format!("{}\"", "#".repeat(marks)), format!("\"{};", "#".repeat(marks)));
        return Some(text.strip_prefix(&open)?.split_once(&close)?.0.to_owned());
    }
    let mut out = String::new();
    let mut signs = text.strip_prefix('"')?.chars().peekable();
    while let Some(sign) = signs.next() {
        match sign {
            '"' => return Some(out),
            '\\' => match signs.next()? {
                'n' => out.push('\n'),
                // The next line begins with its first letter.
                '\n' => while signs.next_if(|c| c.is_whitespace()).is_some() {},
                other => out.push(other),
            },
            sign => out.push(sign),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r###"
const SAID: &str = "\
One \"word\".
    Two.
";
const RAW: &str = r##"a "b""##;
"###;

    #[test]
    fn a_text_is_read_as_the_compiler_reads_it() {
        assert_eq!(constant(FILE, "SAID").unwrap(), "One \"word\".\n    Two.\n");
        assert_eq!(constant(FILE, "RAW").unwrap(), "a \"b\"");
        assert_eq!(constant(FILE, "NONE"), None);
    }

    /// The engine that this program lies in, without a game.
    #[test]
    fn the_source_of_the_engine_answers() {
        let engine = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
        let files = files(engine, None);
        let tell = |about: &str| answer(engine, &files, about).unwrap_or_else(|| panic!("nothing about {about}"));
        for (about, parts) in [
            (
                "ambient2",
                &[
                    "the component `ambient2`; in code agentengine_game::sprite::Ambient2",
                    "energy: f32, // at least 0, = 0.12",
                ][..],
            ),
            ("Step", &["in code agentengine_game::Step", "pub fn spawn(&mut self, world: &mut World, prefab: &str"]),
            ("Physics", &["agentengine_game::physics::Physics", "pub fn ray(&self"]),
            ("clip", &["agentengine_game::animation::Clip", "agentengine_game::sprite::Clip", "SpriteAnimation::clip"]),
            ("quick_effects", &["In agentengine_game::Settings", "pub quick_effects: bool"]),
            ("effects", &["[emitters.puff]", "pub struct Effect"]),
            ("sheets", &["terrains.grass", "in code agentengine_game::sprite::Sheet", "47 tiles by sides and corners"]),
            ("agentengine_game::sprite::Terrain", &["in code agentengine_game::sprite::Terrain"]),
            ("scenes", &["[entities.crate]", "ambient2, "]),
            (
                "lookdev",
                &[
                    "stills = [",
                    "in code agentengine_game::critic::Limits",
                    "pub key_to_fill: Option<[f64; 2]>",
                    "dark-grey, ",
                ],
            ),
            ("model", &["// In agentengine_game::Mesh", "        part: String,", "    },"]),
            ("", &["`playtest`", "sprite_animation"]),
        ] {
            let text = tell(about);
            for part in parts {
                assert!(text.contains(part), "`{part}` is not in\n{text}");
            }
        }
        // Each page is there, and all topics have their text.
        for (name, file) in PAGES {
            assert!(engine.join(file).is_file(), "{name}");
        }
        TOPICS.iter().for_each(|(name, ..)| assert!(tell(name).lines().count() > 9, "{name}"));
        // A topic of a running game has its text here too, or is one that only the program knows.
        let game = fs::read_to_string(engine.join("crates/game/src/describe.rs")).unwrap();
        let arms = game.split_once("match about {").and_then(|(_, rest)| rest.split_once("_ => {}")).unwrap().0;
        let topics: Vec<&str> =
            arms.lines().filter_map(|line| line.strip_prefix("        \"")?.split('"').next()).collect();
        assert!(topics.contains(&"lookdev"), "{topics:?}");
        for topic in topics.into_iter().filter(|name| !RUNNING.contains(name)) {
            let known = PAGES.iter().map(|(name, _)| name).chain(TOPICS.iter().map(|(name, ..)| name));
            assert!(known.into_iter().any(|name| *name == topic), "{topic}");
        }
        assert!(!tell("sprite::Terrain").contains("land::Terrain"));
        assert_eq!(answer(engine, &files, "ambiant2"), None);
        assert!(unknown(engine, &files, "ambiant2").to_string().contains("did you mean `ambient2`"));
        assert!(unknown(engine, &files, "enemy_flat").to_string().contains("agentengine add system/enemy-flat"));
    }

    #[test]
    fn a_component_is_called_as_the_derive_calls_it() {
        let derived = "#[derive(Clone, Reflect, Component)]";
        for (name, attributes, wanted) in [
            ("EnemyFlat", derived, Some("enemy_flat")),
            ("Transform2", derived, Some("transform2")),
            ("HTTPServer", derived, Some("http_server")),
            ("Enemy", "#[derive(Clone, Component)]\n#[component(name = \"foe\")]", Some("foe")),
            ("Enemy", "#[derive(Clone, Reflect)]", None),
        ] {
            assert_eq!(component(name, attributes).as_deref(), wanted);
        }
    }
}
