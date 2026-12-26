//! The names in the code of a game: `step.sound("hit", ..)` of a sound that nobody has is told by the compiler to
//! nobody, and by the running game only once it is played.
use crate::base::Base;
use agentengine_core::Fault;
use agentengine_reflect::closest;
use std::path::Path;

/// The calls of [`Step`](crate::Step) and [`Start`](crate::Start) that name something, and whether the world comes before
/// the name.
const CALLS: [(&str, bool); 10] = [
    ("sound", false),
    ("speech", false),
    ("music", false),
    ("stinger", false),
    ("load", false),
    ("effect", true),
    ("effect_for", true),
    ("spawn", true),
    ("decal", true),
    ("load_scene", true),
];

/// A name as somebody has written it.
#[derive(Debug, PartialEq)]
struct Named<'a> {
    call: &'static str,
    name: &'a str,
    line: u32,
    /// Nobody keeps what comes back, and so nobody can end it later.
    is_dropped: bool,
}

/// What the code in `src` names and nobody has. A name that is put together, or comes from somewhere else, is left alone.
pub fn mistakes(base: &Base) -> Vec<Fault> {
    let mut faults = Vec::new();
    for (shown, text) in code(base) {
        for one in named(&text) {
            if let Some(fault) = wrong(base, &one) {
                faults.push(fault.at(shown.clone(), one.line));
            }
        }
    }
    faults
}

/// The files in `src` with their paths in the game, without the tests.
pub fn code(base: &Base) -> Vec<(String, String)> {
    let mut files = Vec::new();
    rust_files(&base.folder.join("src"), &mut files);
    files.sort();
    let shown = |file: &Path| file.strip_prefix(&base.folder).unwrap_or(file).display().to_string().replace('\\', "/");
    files.iter().filter_map(|file| Some((shown(file), std::fs::read_to_string(file).ok()?))).collect()
}

fn rust_files(folder: &Path, found: &mut Vec<std::path::PathBuf>) {
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = item.path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|end| end == "rs")
            && path.file_name().is_some_and(|name| name != "tests.rs")
        {
            found.push(path);
        }
    }
}

fn wrong(base: &Base, one: &Named) -> Option<Fault> {
    let (name, library) = (one.name, &base.library);
    let missing = |what: &str, all: &mut dyn Iterator<Item = &str>| {
        let all: Vec<&str> = all.collect();
        let is_there = all.contains(&name);
        (!is_there).then(|| Fault::new(format!("there is no {what} `{name}`")).fix(closest(name, all.iter().copied())))
    };
    match one.call {
        "sound" | "speech" => crate::sound::find(name, library).err(),
        "music" => crate::sound::has_music(name, library).err(),
        "stinger" => crate::sound::has_stinger(name, library).err(),
        "effect" | "effect_for" => {
            let files = library.texts(crate::effects::FOLDER).ok()?;
            let own = files.iter().map(|(name, ..)| name.as_str());
            let fault = missing("effect", &mut own.chain(crate::particles::names().map(|name| name as &str)));
            let is_endless = one.call == "effect" && one.is_dropped && crate::effects::is_endless(name, library);
            fault.or_else(|| is_endless.then(|| crate::effects::endless(name)))
        }
        "spawn" => missing("prefab", &mut base.scenes.prefabs()),
        "decal" => crate::ground::look(name, library).err(),
        _ => missing("scene", &mut base.scenes.scenes()),
    }
    // A file that is there and has a mistake is told by whoever reads all of them.
    .filter(|fault| !base.folder.join(&fault.file).is_file())
}

/// All names in the text of a program that stand directly in one of the [`CALLS`].
fn named(text: &str) -> Vec<Named<'_>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(next) = skip(text, at) {
        let rest = &text[at..];
        if rest.starts_with("#[cfg(test)]") {
            // What a test names, it may have made itself.
            break;
        }
        if next == at + 1
            && let Some(one) = call(text, at)
        {
            found.push(one);
        }
        at = next;
    }
    found
}

/// Behind the character, comment or text at `at`.
fn skip(text: &str, at: usize) -> Option<usize> {
    let rest = &text[at..];
    let first = rest.chars().next()?;
    let ends = |end: &str, from: usize| at + rest[from..].find(end).map_or(rest.len(), |i| from + i + end.len());
    Some(if rest.starts_with("//") {
        ends("\n", 2)
    } else if rest.starts_with("/*") {
        ends("*/", 2)
    } else if first == '"' {
        at + 1 + quoted(&rest[1..]).map_or(rest.len() - 1, |text| text.len() + 1)
    } else if let Some(raw) = rest.strip_prefix('r').map(|rest| rest.trim_start_matches('#')).filter(|raw| {
        let before = text[..at].chars().next_back();
        raw.starts_with('"') && !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
    }) {
        let marks = rest.len() - 1 - raw.len();
        ends(&format!("\"{}", "#".repeat(marks)), marks + 2)
    } else if rest.starts_with("'\"'") || rest.starts_with("'\\\"'") {
        ends("'", 2)
    } else {
        at + first.len_utf8()
    })
}

/// The inside of a text, up to its end.
fn quoted(rest: &str) -> Option<&str> {
    let mut escaped = false;
    let end = rest.char_indices().find(|(_, c)| {
        let ends = *c == '"' && !escaped;
        escaped = *c == '\\' && !escaped;
        ends
    })?;
    Some(&rest[..end.0])
}

/// `.sound("hit",` behind `step` or `start`, whose dot is at `at`.
fn call(text: &str, at: usize) -> Option<Named<'_>> {
    let rest = text[at..].strip_prefix('.')?;
    let owner = text[..at].trim_end();
    let word = owner.rfind(|c: char| !c.is_alphanumeric() && c != '_').map_or(owner, |i| &owner[i + 1..]);
    // Any other thing can have a method of this name.
    if !["step", "start"].contains(&word) {
        return None;
    }
    let before = owner[..owner.len() - word.len()].trim_end();
    let is_dropped = [";", "{", "}", "=>", "_ ="].iter().any(|end| before.ends_with(end));
    let (name, inside) = rest.split_once('(')?;
    let (call, after_world) = CALLS.into_iter().find(|(call, _)| *call == name.trim())?;
    if call == "load" && word == "step" {
        // That is a saved game.
        return None;
    }
    let inside = if after_world {
        let (world, inside) = inside.split_once(',')?;
        world.chars().all(|c| c.is_alphanumeric() || "_.&* \n".contains(c)).then_some(inside)?
    } else {
        inside
    };
    let start = inside.trim_start().strip_prefix('"')?;
    let name = quoted(start)?;
    // `"hit".to_owned()` and the like are more than a name.
    let is_whole = start[name.len() + 1..].trim_start().starts_with([',', ')']);
    let line = text[..text.len() - start.len()].matches('\n').count() as u32 + 1;
    (is_whole && !name.contains(['\\', '{'])).then_some(Named { call, name, line, is_dropped })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[derive(Clone, Reflect)]
    struct Empty {
        world: World,
    }
    impl Game for Empty {
        const NAME: &str = "empty";
        type Command = ();
        fn new(start: &mut Start) -> agentengine_core::Result<Self> {
            Ok(Self { world: start.world() })
        }
        fn step(&mut self, _: &mut Step<()>) {}
    }

    #[test]
    fn only_a_name_that_stands_there_by_itself_is_one() {
        let text = r##"
fn step(step: &mut Step<()>) {
    // step.sound("comment", ());
    step.sound("hit", at).volume = 0.5; /* step.sound("gone", ()) */
    step
        .effect(
            &mut self.world,
            "sparks",
            at,
        );
    step.sound(&format!("hit-{i}"), ());
    step.sound(if hard { "thud" } else { "tap" }, ());
    step.sound("a".repeat(2).as_str(), ());
    let c = '"'; self.sound("mine", ()); band.music("own");
    let told = "step.sound(\"text\", ())"; let raw = r#"step.sound("raw", ())"#;
    let _ = start.spawn(&mut world, "crate", "box", ());
    world.spawn("hero"); step.spawn(&mut worlds[name(1, 2)], "odd", "x", ());
    step.music("theme.ogg"); step.stinger("won"); step.load("quick");
}
#[cfg(test)]
mod tests { fn a() { step.sound("test", ()); } }
"##;
        let all: Vec<_> = named(text).into_iter().map(|one| (one.call, one.name, one.line)).collect();
        let wanted = [
            ("sound", "hit", 4),
            ("effect", "sparks", 8),
            ("spawn", "crate", 16),
            ("music", "theme.ogg", 18),
            ("stinger", "won", 18),
        ];
        assert_eq!(all, wanted);
    }

    #[test]
    fn what_nobody_has_is_told_with_its_line_and_the_closest_name() {
        let folder = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &str| {
            let file = folder.path().join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        write("assets/scenes/main.toml", "[entities.a]\ntransform = {}\n");
        write("assets/prefabs/crate.toml", "transform = {}\n");
        write("assets/music/calm.toml", "[layers.all]\nfile = \"wind\"\n[stingers]\nfound = \"coin\"\n");
        let good = "step.sound(\"coin\", ()); step.music(\"calm\"); step.stinger(\"found\"); step.stinger(\"coin\");
            step.effect(&mut w, \"sparks\", at); step.effect_for(&mut w, \"magic\", at, 1.);
            let glow = step.effect(&mut w, \"magic\", at); start.load(\"main\");
            step.spawn(&mut w, \"crate\", \"a\", ()); step.decal(&mut w, \"scorch\", a, b, 1.);";
        write("src/state.rs", good);
        let base = Base::open::<Empty>(folder.path()).unwrap();
        let told = || mistakes(&base).iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(told(), [""; 0]);
        write(
            "src/kit/show.rs",
            "step.sound(\"coim\", ());\nstep.music(\"clam\");\nstep.stinger(\"fund\");\nstep.effect(&mut w, \"spark\", at);
step.effect(&mut w, \"magic\", at);\nstep.spawn(&mut w, \"crat\", \"a\", ());\nstep.decal(&mut w, \"scorh\", a, b, 1.);
step.load_scene(&mut w, \"mian\");\n",
        );
        let told = told();
        let wanted = ["coin", "calm", "found", "sparks", "effect_for", "crate", "scorch", "main"];
        assert_eq!(told.len(), wanted.len(), "{told:#?}");
        for (i, (one, fix)) in told.iter().zip(wanted).enumerate() {
            assert!(one.contains(&format!("src/kit/show.rs:{}", i + 1)) && one.contains(fix), "{one}");
        }
    }
}
