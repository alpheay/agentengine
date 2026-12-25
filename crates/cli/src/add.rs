//! `add`: copies pieces of the engine into a game, wires them, and brings them up to date later. From then on they
//! belong to the game, so nothing that it has changed is touched without being asked.
use crate::compile::many;
use crate::engine::{self, Engine, Game};
use crate::games;
use crate::kit::{self, File, Kit};
use crate::kits::{bytes, indented, one, short, whole};
use crate::out::Context;
use crate::problem::{Problem, Result};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

/// The texts of so many pieces are shown at once.
const TEXTS: usize = 4;
const LIST: &str = "kits.toml";
const CREDITS: &str = "CREDITS.md";
const CODE: &str = "src/kit.rs";
/// Instead of a hash, for a file that the game had before the piece came.
const OWN: &str = "own";
/// The lines between these belong to `add`, and all others to the game.
const CODE_MARKS: [&str; 2] = ["// <kits> `agentengine add` writes these lines.", "// </kits>"];
const CREDITS_MARKS: [&str; 2] = ["<!-- <kits> `agentengine add` writes these lines. -->", "<!-- </kits> -->"];

/// What a game has of the pieces, as `kits.toml` keeps it.
#[derive(Debug, Default, PartialEq)]
pub struct List(pub BTreeMap<String, Entry>);

#[derive(Debug, Default, PartialEq)]
pub struct Entry {
    /// The version of the engine that it was copied from.
    pub engine: String,
    /// Each file with the hash of what was copied.
    pub files: BTreeMap<String, String>,
}

impl List {
    pub fn read(root: &Path) -> Result<Self> {
        let Ok(text) = fs::read_to_string(root.join(LIST)) else { return Ok(Self::default()) };
        Self::parse(&text)
    }

    fn parse(text: &str) -> Result<Self> {
        let table = text.parse::<toml::Table>().map_err(|e| {
            let line = e.span().map_or(1, |span| text[..span.start].matches('\n').count() + 1);
            let mut problem = Problem::no(e.message().to_owned())
                .fix("`agentengine add` writes this file: take back what was changed in it");
            problem.place = format!("{LIST}:{line}");
            problem
        })?;
        let entry = |value: &toml::Value| {
            let files = value.get("files").and_then(|files| files.as_table()).into_iter().flatten();
            let files = files.filter_map(|(file, hash)| Some((file.clone(), hash.as_str()?.to_owned())));
            let engine = value.get("engine").and_then(|engine| engine.as_str()).unwrap_or_default();
            Entry { engine: engine.to_owned(), files: files.collect() }
        };
        Ok(Self(table.iter().map(|(name, value)| (name.clone(), entry(value))).collect()))
    }

    fn text(&self) -> String {
        let mut text = String::from(
            "# The pieces of Agent Engine in this game, written by `agentengine add`. The numbers tell later which files\n\
             # the game has changed. Those stay as they are, and so do its `own`.\n",
        );
        for (name, entry) in &self.0 {
            let _ = write!(text, "\n[{name:?}]\nengine = {:?}\n[{name:?}.files]\n", entry.engine);
            for (file, hash) in &entry.files {
                let _ = writeln!(text, "{file:?} = {hash:?}");
            }
        }
        text
    }
}

/// The hash of a file, or nothing if it is not there. Git can write other ends of lines, which are no change.
pub fn hash_of(file: &Path) -> Option<String> {
    fs::read(file).ok().map(|bytes| hash(&bytes))
}

/// FNV-1a: it finds changes, and nobody has a reason to deceive it.
fn hash(bytes: &[u8]) -> String {
    let is_text = !bytes[..bytes.len().min(8000)].contains(&0);
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for (i, byte) in bytes.iter().enumerate() {
        if !(is_text && *byte == b'\r' && bytes.get(i + 1) == Some(&b'\n')) {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

/// What was done, by files of the game.
#[derive(Default)]
pub struct Done {
    /// The pieces, needs first.
    pub kits: Vec<String>,
    pub copied: Vec<String>,
    pub updated: Vec<String>,
    pub replaced: Vec<String>,
    /// The game has something else there.
    pub kept: Vec<String>,
    /// The game has deleted them.
    pub away: Vec<String>,
    /// The piece does not have them any more.
    pub gone: Vec<String>,
    /// Other changes, as sentences.
    pub notes: Vec<String>,
    /// What somebody has to do by hand.
    pub todo: Vec<String>,
    size: u64,
}

impl Done {
    pub fn text(&self) -> Vec<String> {
        let mut text = Vec::new();
        if !self.copied.is_empty() {
            text.push(format!("copied: {}", short(self.copied.iter().map(String::as_str), self.size)));
        }
        let mut line = |files: &[String], before: &str, after: &str| {
            if !files.is_empty() {
                text.push(format!("{before}: {}{after}", files.join(", ")));
            }
        };
        line(&self.updated, "updated", "");
        line(&self.replaced, "replaced", " (the old ones are in .x/kits)");
        line(
            &self.kept,
            "left alone, because the game has its own",
            " (`--force` with the name of the piece takes the new)",
        );
        line(&self.away, "not copied again, because the game has deleted them", "");
        line(&self.gone, "no longer part of a piece", " (delete them if nothing uses them)");
        text.extend(self.notes.iter().cloned());
        text.extend(self.todo.iter().map(|todo| format!("todo: {todo}")));
        text
    }

    fn value(&self) -> Value {
        json!({"kits": self.kits, "copied": self.copied, "updated": self.updated, "replaced": self.replaced,
            "kept": self.kept, "deleted": self.away, "gone": self.gone, "notes": self.notes, "todo": self.todo})
    }
}

pub fn run(context: &mut Context, names: &[String], force: bool) -> Result<()> {
    let (engine, game) = engine::find(context)?;
    let game = game?;
    let (kits, flaws) = kit::all(&engine.kits()?);
    let mut asked = Vec::new();
    for name in names {
        let kit = one(&kits, name)?;
        if kit.is_start() {
            return Err(Problem::usage(format!("`{}` is the beginning of a new game", kit.name))
                .fix(format!("agentengine new NAME --start {}", kit.short())));
        }
        if !asked.contains(&kit.name) {
            asked.push(kit.name.clone());
        }
    }
    let list = List::read(&game.root)?;
    let every = names.is_empty();
    if every {
        if list.0.is_empty() {
            return Err(Problem::usage("`add` needs the name of a piece").fix("`agentengine kits` lists all"));
        }
        if force {
            return Err(Problem::usage("`--force` needs the names of the pieces whose files it may replace")
                .fix(format!("some of: {}", list.0.keys().cloned().collect::<Vec<_>>().join(", "))));
        }
        asked = list.0.keys().filter(|name| kits.iter().any(|kit| kit.name == **name)).cloned().collect();
    }
    let done = copy(&engine, &game, &kits, &flaws, &asked, every, force)?;
    let needs: Vec<&str> = done.kits.iter().filter(|name| !asked.contains(name)).map(String::as_str).collect();
    let is_new = [&done.copied, &done.updated, &done.replaced].iter().any(|files| !files.is_empty());
    let has = if is_new { "the game has" } else { "the game already has" };
    let first = match (every, needs.is_empty()) {
        (true, _) if !is_new => {
            format!("{} up to date with the engine", if asked.len() == 1 { "the piece is" } else { "all pieces are" })
        }
        (true, _) => format!("brought {} up to date", many(asked.len(), "piece")),
        (false, true) => format!("{has} {}", asked.join(", ")),
        (false, false) => format!("{has} {}, and what it needs: {}", asked.join(", "), needs.join(", ")),
    };
    let mut text = vec![first];
    text.extend(done.text());
    let mut value = done.value();
    if !every {
        let asked: Vec<&Kit> = kits.iter().filter(|kit| asked.contains(&kit.name)).collect();
        for kit in &asked {
            value["use"][&kit.name] = kit.usage.as_str().into();
        }
        if asked.len() > TEXTS {
            text.push(together(&game.root, &asked)?);
        } else {
            text.extend(asked.iter().map(|kit| format!("\nuse {}:\n{}", kit.name, indented(&kit.usage))));
        }
        if !needs.is_empty() {
            text.push(match needs.as_slice() {
                [one] => format!("\n`agentengine kits {one}` tells how to use what came with it"),
                all => format!("\n`agentengine kits NAME` tells how to use what came with it: {}", all.join(", ")),
            });
        }
    }
    whole(context, text, &value);
    Ok(())
}

/// Nobody reads the texts of many pieces at once. They go into one file, and the answer tells what stands where.
fn together(root: &Path, kits: &[&Kit]) -> Result<String> {
    let (mut all, mut places) = (String::new(), Vec::new());
    for kit in kits {
        let first = all.lines().count() + 1;
        let _ = writeln!(all, "=== {} ===\n{}\n", kit.name, kit.usage.trim_end());
        let about = kit.about.split_once(['.', ':']).map_or(kit.about.as_str(), |(first, _)| first);
        places.push(format!("  {:<24} {:<10} {about}", kit.name, format!("{first}-{}", all.lines().count() - 1)));
    }
    let file = games::folder(root, "kits")?.join("use.txt");
    write(&file, all.as_bytes())?;
    let file = file.strip_prefix(root).unwrap_or(&file).display();
    Ok(format!("\nHow to use them is in {file}, by lines. `agentengine kits NAME` shows one.\n{}", places.join("\n")))
}

/// Bring these pieces and what they need into the game. `every` says that nobody asked for one of them by name, so
/// what the game has deleted stays away.
pub fn copy(
    engine: &Engine,
    game: &Game,
    kits: &[Kit],
    flaws: &[kit::Flaw],
    asked: &[String],
    every: bool,
    force: bool,
) -> Result<Done> {
    let root = &game.root;
    let mut list = List::read(root)?;
    let wanted = kit::with_needs(kits, asked);
    for kit in &wanted {
        let file = format!("kits/{}/", kit.name);
        if let Some(flaw) = flaws.iter().find(|flaw| flaw.place.starts_with(&file)) {
            let mut problem = Problem::no(flaw.cause.clone()).fix(flaw.fix.clone());
            problem.place.clone_from(&flaw.place);
            return Err(problem);
        }
    }
    let version = engine.version();
    let mut done = Done { kits: wanted.iter().map(|kit| kit.name.clone()).collect(), ..Done::default() };
    // Before the first file, so that a mistake in it leaves all as it was.
    let old_code = fs::read_to_string(root.join(CODE)).ok();
    code(old_code.as_deref(), &[])?;
    let mut sources = Vec::new();
    for kit in &wanted {
        let old = list.0.remove(&kit.name).unwrap_or_default();
        let mut entry = Entry { engine: version.clone(), files: BTreeMap::new() };
        let may = force && asked.contains(&kit.name);
        for file in kit.files() {
            let known = old.files.get(&file.to);
            entry.files.insert(file.to.clone(), take(root, &file, known, every, may, &mut done)?);
            if done.copied.last() == Some(&file.to) {
                sources.push(file.from);
            }
        }
        let left = old.files.keys().filter(|file| !entry.files.contains_key(*file));
        let ours: Vec<String> = kit.files().into_iter().map(|file| file.to).collect();
        done.gone.extend(left.filter(|file| !ours.contains(file) && root.join(file).exists()).cloned());
        list.0.insert(kit.name.clone(), entry);
    }
    done.size = bytes(sources.iter().map(PathBuf::as_path));
    // A piece of which nothing is left has gone from the game. While another needs it, the list still says so, or it
    // would come back.
    loop {
        let before = list.0.len();
        let needed: BTreeSet<&String> =
            kits.iter().filter(|kit| list.0.contains_key(&kit.name)).flat_map(|kit| &kit.needs).collect();
        list.0.retain(|name, entry| {
            let is_there = || entry.files.is_empty() || entry.files.keys().any(|file| root.join(file).exists());
            done.kits.contains(name) && !every || needed.contains(name) || is_there()
        });
        if list.0.len() == before {
            break;
        }
    }
    wire(game, &list, old_code.as_deref(), &mut done)?;
    credits(root, &list, kits, &mut done)?;
    let missing: Vec<&str> = {
        // What fits both worlds needs only one of them.
        let has_one = kit::FEATURES.iter().any(|feature| game.features.contains(*feature));
        let kits = wanted.iter().filter(|kit| !(kit.world == kit::World::Any && has_one));
        let needed: BTreeSet<&str> = kits.flat_map(|kit| kit.features.iter().copied()).collect();
        needed.into_iter().filter(|feature| !game.features.contains(*feature)).collect()
    };
    if !missing.is_empty() {
        let manifest = fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
        done.todo.push(format!("Cargo.toml: {}", with_features(&manifest, &missing)));
    }
    write(&root.join(LIST), list.text().as_bytes())?;
    Ok(done)
}

/// Copy one file, unless the game has its own. The answer is what to keep in the list.
fn take(root: &Path, file: &File, known: Option<&String>, every: bool, may: bool, done: &mut Done) -> Result<String> {
    let to = root.join(&file.to);
    let content = fs::read(&file.from).map_err(|e| Problem::file(&file.from, &e))?;
    let new = hash(&content);
    match hash_of(&to) {
        None if every && known.is_some() => {
            done.away.push(file.to.clone());
            return Ok(known.cloned().unwrap_or(new));
        }
        None => done.copied.push(file.to.clone()),
        Some(now) if now == new => return Ok(new),
        Some(now) if known == Some(&now) => done.updated.push(file.to.clone()),
        Some(_) if !may => {
            done.kept.push(file.to.clone());
            return Ok(known.map_or(OWN, String::as_str).to_owned());
        }
        Some(_) => {
            let old = games::folder(root, "kits")?.join(&file.to);
            write(&old, &fs::read(&to).map_err(|e| Problem::file(&to, &e))?)?;
            done.replaced.push(file.to.clone());
        }
    }
    write(&to, &content)?;
    Ok(new)
}

fn write(file: &Path, content: &[u8]) -> Result<()> {
    let folder = file.parent().unwrap_or(file);
    fs::create_dir_all(folder).and_then(|()| fs::write(file, content)).map_err(|e| Problem::file(file, &e))
}

/// The modules in `src/kit.rs`, `mod kit;` in the crate, and whether the game calls `kit::types`.
fn wire(game: &Game, list: &List, old: Option<&str>, done: &mut Done) -> Result<()> {
    let root = &game.root;
    // Only what is there: the game can have deleted the code of a piece.
    let files = list.0.values().flat_map(|entry| entry.files.keys());
    let codes = files.filter_map(|file| {
        let module = file.strip_prefix("src/kit/")?.strip_suffix(".rs")?;
        let text = fs::read_to_string(root.join(file)).ok()?;
        Some((module.to_owned(), kit::has_types(&text)))
    });
    let mut modules: Vec<(String, bool)> = codes.collect();
    modules.sort();
    if old.is_none() && modules.is_empty() {
        return Ok(());
    }
    let new = code(old, &modules)?;
    if old != Some(&new) {
        write(&root.join(CODE), new.as_bytes())?;
    }
    if modules.is_empty() {
        return Ok(());
    }
    let shown = |file: &Path| file.strip_prefix(root).unwrap_or(file).display().to_string().replace('\\', "/");
    let mut texts = Vec::new();
    for file in &game.crates {
        texts.push((file, fs::read_to_string(file).map_err(|e| Problem::file(file, &e))?));
    }
    // The crate with the modules of the game, if it has a library and a program.
    let count = |text: &str| text.lines().filter(|line| module_of(line).is_some()).count();
    texts.sort_by_key(|(_, text)| std::cmp::Reverse(count(text)));
    let has = |text: &str| text.lines().any(|line| module_of(line) == Some("kit"));
    match texts.first() {
        _ if texts.iter().any(|(_, text)| has(text)) => {}
        Some((file, text)) => {
            write(file, with_module(text).as_bytes())?;
            done.notes.push(format!("{} has the new line `mod kit;`", shown(file)));
        }
        None => done.todo.push("`mod kit;` in the file with which the crate of the game begins".into()),
    }
    if modules.iter().any(|(_, types)| *types) {
        let own: Vec<(String, String)> = kit::files_in(&root.join("src"))
            .into_iter()
            .filter(|(path, _)| path.ends_with(".rs") && path != "kit.rs" && !path.starts_with("kit/"))
            .filter_map(|(path, file)| Some((format!("src/{path}"), fs::read_to_string(file).ok()?)))
            .collect();
        if !own.iter().any(|(_, text)| text.contains("kit::types(")) {
            let place = own.iter().find_map(|(path, text)| {
                let line = text.lines().position(|line| line.trim_start().starts_with("fn types("))?;
                Some(format!("{path}:{}: `crate::kit::types(types);` in `fn types`", line + 1))
            });
            done.todo.push(place.unwrap_or_else(|| {
                "`fn types(types: &mut Types) { crate::kit::types(types); }` in `impl Game for ..`".into()
            }));
        }
    }
    Ok(())
}

/// `knight` for `pub mod knight;`.
fn module_of(line: &str) -> Option<&str> {
    let line = line.trim_end().strip_suffix(';')?;
    let line = line.strip_prefix("pub(crate) ").or(line.strip_prefix("pub ")).unwrap_or(line);
    line.strip_prefix("mod ").map(str::trim)
}

/// The file with `mod kit;` where the other modules are, in the order of the alphabet.
fn with_module(text: &str) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    let modules = || lines.iter().enumerate().filter_map(|(at, line)| Some((at, module_of(line)?)));
    let after = modules().find(|(_, name)| *name > "kit").map(|(at, _)| at);
    let at = match (after, modules().next_back()) {
        (Some(mut at), _) => {
            // What stands above a module belongs to it.
            while at > 0
                && ["#[", "//"].iter().any(|own| lines[at - 1].starts_with(own))
                && !lines[at - 1].starts_with("//!")
            {
                at -= 1;
            }
            at
        }
        (None, Some((at, _))) => at + 1,
        (None, None) => {
            let head = |line: &&&str| line.is_empty() || line.starts_with("//!") || line.starts_with("#![");
            lines.iter().take_while(head).count()
        }
    };
    let alone = modules().next().is_none();
    lines.splice(at..at, ["mod kit;"].into_iter().chain((alone && at < lines.len()).then_some("")));
    lines.join("\n") + "\n"
}

/// `src/kit.rs` with these modules. The flag says whether one has components.
fn code(old: Option<&str>, modules: &[(String, bool)]) -> Result<String> {
    let mut own = String::new();
    for (module, _) in modules {
        let _ = writeln!(own, "pub mod {module};");
    }
    let calls: Vec<&str> = modules.iter().filter(|(_, types)| *types).map(|(module, _)| module.as_str()).collect();
    let name = if calls.is_empty() { "_types" } else { "types" };
    let _ = write!(
        own,
        "{}/// The components of the pieces. `types` of the game calls it.\n\
         pub fn types({name}: &mut agentengine_game::prelude::Types) {{",
        if modules.is_empty() { "" } else { "\n" }
    );
    for call in &calls {
        let _ = write!(own, "\n    {call}::types(types);");
    }
    own.push_str(if calls.is_empty() { "}\n" } else { "\n}\n" });
    between(old.unwrap_or(include_str!("../templates/common/src/kit.rs")), CODE_MARKS, &own).ok_or_else(|| {
        let mut problem = Problem::no("this file is no list of pieces")
            .fix(format!("call it differently, or give it the lines `{}` and `{}`", CODE_MARKS[0], CODE_MARKS[1]));
        problem.place = CODE.into();
        problem
    })
}

/// The text with something new between the two lines.
fn between(text: &str, marks: [&str; 2], new: &str) -> Option<String> {
    // The first words are enough, if somebody has shortened the line.
    let [start, end] = marks.map(|mark| mark.split(" `").next().unwrap_or(mark));
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.iter().position(|line| line.trim().starts_with(start))?;
    let last = first + lines[first..].iter().position(|line| line.trim().starts_with(end))?;
    let mut out = lines[..=first].join("\n") + "\n" + new + &lines[last..].join("\n");
    out.push('\n');
    Some(out)
}

/// Who made the files of others, in `CREDITS.md`. The export gives it to the players.
fn credits(root: &Path, list: &List, kits: &[Kit], done: &mut Done) -> Result<()> {
    let file = root.join(CREDITS);
    let old = fs::read_to_string(&file).ok();
    let mut lines: Vec<String> = Vec::new();
    for name in list.0.keys() {
        match kits.iter().find(|kit| kit.name == *name) {
            Some(kit) => lines.extend(kit.from.iter().map(|from| kit::credit(name, from))),
            // The engine does not have the piece any more, but the game still has its files.
            None => {
                let own = format!("- {name}: ");
                lines.extend(
                    old.iter().flat_map(|old| old.lines()).filter(|line| line.starts_with(&own)).map(str::to_owned),
                );
            }
        }
    }
    let has = old.as_deref().is_some_and(|old| old.lines().any(|line| line.starts_with("<!-- <kits>")));
    if lines.is_empty() && !has {
        return Ok(());
    }
    let own = lines.iter().map(|line| format!("{line}\n")).collect::<String>();
    let fresh = |before: &str| format!("{before}{}\n{}\n", CREDITS_MARKS[0], CREDITS_MARKS[1]);
    let text = match &old {
        Some(old) if has => old.clone(),
        Some(old) => fresh(&format!("{}\n\n", old.trim_end())),
        None => fresh("# Credits\n\nThe players get this file with the game.\n\n"),
    };
    let Some(new) = between(&text, CREDITS_MARKS, &own) else {
        let mut problem = Problem::no(format!("the line `{}` is missing", CREDITS_MARKS[1])).fix("put it back");
        problem.place = CREDITS.into();
        return Err(problem);
    };
    if old.as_deref() != Some(&new) {
        write(&file, new.as_bytes())?;
        done.notes.push(format!("{CREDITS} names {}", many(lines.len(), "work") + " of others"));
    }
    Ok(())
}

/// The line of the engine in Cargo.toml with these features too, as the game writes it.
fn with_features(manifest: &str, missing: &[&str]) -> String {
    let more = missing.iter().map(|feature| format!("{feature:?}")).collect::<Vec<_>>().join(", ");
    let line = manifest.lines().find(|line| line.starts_with("agentengine-game"));
    if let Some((before, after)) = line.and_then(|line| line.split_once("features = ["))
        && let Some((features, after)) = after.split_once(']')
    {
        let comma = if features.trim().is_empty() { "" } else { ", " };
        return format!("{before}features = [{features}{comma}{more}]{after}");
    }
    format!("{more} in the `features` of agentengine-game")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_comes_back_as_it_was() {
        let entry = Entry {
            engine: "0.1.0 a10f936".into(),
            files: [("assets/prefabs/knight.toml".into(), "00ff".into())].into(),
        };
        let list = List([("character/knight".into(), entry), ("feel/none".into(), Entry::default())].into());
        assert_eq!(List::parse(&list.text()).unwrap(), list);
        let problem = List::parse("a = 1\nb = = 2\n").unwrap_err();
        assert_eq!(problem.place, "kits.toml:2");
    }

    #[test]
    fn ends_of_lines_are_no_change() {
        assert_eq!(hash(b"a\r\nb\n"), hash(b"a\nb\n"));
        assert_ne!(hash(b"\0a\r\nb"), hash(b"\0a\nb"));
        assert_ne!(hash(b"a\rb"), hash(b"ab"));
    }

    #[test]
    fn the_module_goes_to_the_others() {
        for (old, new) in [
            ("//! A.\nmod state;\n\nfn main() {}\n", "//! A.\nmod kit;\nmod state;\n\nfn main() {}\n"),
            ("mod a;\npub mod b;\nuse x;\n", "mod a;\npub mod b;\nmod kit;\nuse x;\n"),
            ("mod a;\n#[cfg(x)]\nmod z;\n", "mod a;\nmod kit;\n#[cfg(x)]\nmod z;\n"),
            ("//! A.\n\nfn main() {}\n", "//! A.\n\nmod kit;\n\nfn main() {}\n"),
        ] {
            assert_eq!(with_module(old), new);
        }
        assert_eq!(module_of("pub(crate) mod kit;"), Some("kit"));
        assert_eq!(module_of("    let kit;"), None);
    }

    #[test]
    fn the_list_of_modules_leaves_the_rest_alone() {
        let one = code(None, &[("a".into(), false), ("b".into(), true)]).unwrap();
        assert!(one.contains("pub mod a;\npub mod b;\n") && one.contains("    b::types(types);\n}"), "{one}");
        let own = one + "\npub mod mine;\n";
        let two = code(Some(&own), &[]).unwrap();
        assert!(two.contains("pub fn types(_types: ") && two.ends_with("}\n// </kits>\n\npub mod mine;\n"), "{two}");
        assert_eq!(code(Some("pub fn kit() {}\n"), &[]).unwrap_err().place, "src/kit.rs");
        // A new game begins with the same.
        assert_eq!(code(None, &[]).unwrap(), include_str!("../templates/common/src/kit.rs"));
    }

    #[test]
    fn the_line_for_a_feature_is_the_one_of_the_game() {
        let manifest = "[dependencies]\nagentengine-game = { path = \"e\", features = [\"physics\"] }\n";
        let line = with_features(manifest, &["physics-flat"]);
        assert_eq!(line, "agentengine-game = { path = \"e\", features = [\"physics\", \"physics-flat\"] }");
        assert_eq!(with_features("", &["physics"]), "\"physics\" in the `features` of agentengine-game");
    }
}
