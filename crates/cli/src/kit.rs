//! What a piece of the folder `kits` is: its `kit.toml`, its files, and where they go in a game.
//!
//! The folder `kits` takes this file for its build and its tests, so that everybody reads a piece in the same way. It
//! needs nothing but `toml`. `kits/Making.md` tells how a piece is made.
use super::closest::closest;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use toml::{Table, Value};

/// The group whose pieces are the beginning of a new game.
pub const START: &str = "start";
/// The features of `agentengine-game` that a piece can need.
pub const FEATURES: [&str; 2] = ["physics", "physics-flat"];
/// What only `physics` knows, by its name in the files and in the code. What ends with a 2 belongs to `physics-flat`.
const BODIES: [&str; 5] = ["body", "character", "collider", "joint", "turns"];
const CODE: [&str; 7] = ["Body", "Character", "Collider", "Joint", "Physics", "Navigation", "Turns"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum World {
    Space,
    Flat,
    /// It fits both.
    #[default]
    Any,
}
const WORLDS: [(&str, World); 3] = [("space", World::Space), ("flat", World::Flat), ("any", World::Any)];

impl World {
    pub fn name(self) -> &'static str {
        WORLDS.iter().find(|(_, world)| *world == self).map_or("any", |(name, _)| name)
    }
}

/// How `picture.jpg` is made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    /// A scene in `demo/`. Nothing means `demo/demo.rs`, or the starting point itself.
    pub scene: Option<String>,
    /// Steps as in `agentengine do`.
    pub script: String,
    pub view: String,
}

/// Where files of somebody else come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct From {
    /// Paths in the piece. A folder stands for all that is in it.
    pub files: Vec<String>,
    pub title: String,
    pub author: String,
    pub licence: String,
    pub source: String,
    pub date: String,
    pub changed: String,
}

/// What was measured when the picture was made, in `cost.toml`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cost {
    /// Only of a scene in space.
    pub triangles: Option<u64>,
    pub draws: Option<u64>,
    /// Milliseconds of the graphics card for the picture.
    pub draw: f64,
    /// The computer on which this was.
    pub on: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kit {
    /// `character/knight`.
    pub name: String,
    pub folder: PathBuf,
    pub about: String,
    pub tags: Vec<String>,
    pub world: World,
    pub needs: Vec<String>,
    pub usage: String,
    pub picture: Picture,
    pub from: Vec<From>,
    /// How the files that are no text were made, if nobody else made them.
    pub made: String,
    /// The features of the engine that a game must have for it.
    pub features: Vec<&'static str>,
    pub cost: Option<Cost>,
}

/// A file of a piece, and its path in a game.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct File {
    pub to: String,
    pub from: PathBuf,
}

/// What is wrong with a piece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flaw {
    pub place: String,
    pub cause: String,
    pub fix: String,
}

impl fmt::Display for Flaw {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.place, self.cause)?;
        if self.fix.is_empty() { Ok(()) } else { write!(f, "\n  fix: {}", self.fix) }
    }
}

/// Reads one file strictly: every key is taken once, and what is left over is a mistake.
struct Reader<'a> {
    file: String,
    text: &'a str,
    flaws: Vec<Flaw>,
}

impl Reader<'_> {
    fn flaw(&mut self, key: &str, cause: String, fix: impl Into<String>) {
        let begins = |line: &str| {
            let line = line.trim_start().trim_start_matches('[').trim_start();
            line.strip_prefix(key).is_some_and(|rest| rest.trim_start().starts_with(['=', ']', '.']))
        };
        let line = self.text.lines().position(begins).filter(|_| !key.is_empty());
        let place = line.map_or_else(|| self.file.clone(), |line| format!("{}:{}", self.file, line + 1));
        self.flaws.push(Flaw { place, cause, fix: fix.into() });
    }

    fn known(&mut self, table: &Table, at: &str, known: &[&str]) {
        for key in table.keys().filter(|key| !known.contains(&key.as_str())) {
            self.flaw(key, format!("there is no key `{key}`{at}"), closest(key, known));
        }
    }

    fn text(&mut self, table: &Table, key: &str, need: &str) -> String {
        match table.get(key) {
            Some(Value::String(text)) if !text.trim().is_empty() || need.is_empty() => text.trim().to_owned(),
            Some(Value::String(_)) => {
                self.flaw(key, format!("`{key}` is empty"), need);
                String::new()
            }
            Some(other) => {
                self.flaw(key, format!("`{key}` has to be a text, not {}", other.type_str()), need);
                String::new()
            }
            None if need.is_empty() => String::new(),
            None => {
                self.flaw("", format!("`{key}` is missing"), need);
                String::new()
            }
        }
    }

    fn list(&mut self, table: &Table, key: &str) -> Vec<String> {
        let Some(value) = table.get(key) else { return Vec::new() };
        let all = value.as_array().map(|list| list.iter().map(|one| one.as_str().map(str::to_owned)).collect());
        all.flatten().unwrap_or_else(|| {
            self.flaw(key, format!("`{key}` has to be a list of texts"), "such as [\"one\", \"two\"]");
            Vec::new()
        })
    }
}

/// Lowercase letters, digits and `-`, so that it can be a file, a module and a word on a command line.
fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Paths of `folder`, sorted, with `/`. What the system keeps for itself is left out.
pub fn files_in(folder: &Path) -> Vec<(String, PathBuf)> {
    fn collect(folder: &Path, at: &str, out: &mut Vec<(String, PathBuf)>) {
        for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (path, name) = (item.path(), item.file_name().to_string_lossy().into_owned());
            let own = if at.is_empty() { name.clone() } else { format!("{at}/{name}") };
            if path.is_dir() {
                collect(&path, &own, out);
            } else if name != ".DS_Store" && !name.ends_with('~') {
                out.push((own, path));
            }
        }
    }
    let mut out = Vec::new();
    collect(folder, "", &mut out);
    out.sort();
    out
}

/// Whether a file is text. A licence or a source of others matters for the rest.
fn is_text(path: &str) -> bool {
    let ending = path.rsplit_once('.').map_or("", |(_, ending)| ending);
    ["toml", "rs", "md", "wgsl", "play", "template", "txt", "json", "tmx", "tsx", "csv", "gitignore"].contains(&ending)
}

impl Kit {
    /// Read the piece in this folder, which is `<group>/<name>`.
    pub fn read(folder: &Path) -> (Self, Vec<Flaw>) {
        let part = |path: Option<&Path>| {
            path.and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
        };
        let (group, short) = (part(folder.parent()), part(Some(folder)));
        let name = format!("{group}/{short}");
        let file = folder.join("kit.toml");
        let shown = format!("kits/{name}/kit.toml");
        let (text, unread) = match std::fs::read_to_string(&file) {
            Ok(text) => (text, None),
            Err(e) => (String::new(), Some(e.to_string())),
        };
        let mut reader = Reader { file: shown, text: &text, flaws: Vec::new() };
        let parsed = text.parse::<Table>().map_err(|e| {
            let line = e.span().map_or(1, |span| text[..span.start].matches('\n').count() + 1);
            (line, e.message().trim().to_owned())
        });
        let table = match (unread, parsed) {
            (Some(cause), _) => {
                reader.flaw("", cause, "each piece needs this file, see kits/Making.md");
                Table::new()
            }
            (None, Err((line, cause))) => {
                let place = format!("{}:{line}", reader.file);
                reader.flaws.push(Flaw { place, cause, fix: String::new() });
                Table::new()
            }
            (None, Ok(table)) => table,
        };
        let broken = !reader.flaws.is_empty();
        const KEYS: [&str; 9] = ["about", "tags", "world", "needs", "use", "picture", "from", "made", "features"];
        reader.known(&table, "", &KEYS);
        if !broken && !(is_name(&group) && is_name(&short)) {
            let fix = "use lowercase letters, digits and `-`, and begin with a letter";
            reader.flaw("", format!("`{name}` cannot name a piece"), fix);
        }
        let need = |text: &'static str| if broken { "" } else { text };
        let about = reader.text(&table, "about", need("one or two sentences: what it is, and what it does"));
        let usage =
            reader.text(&table, "use", need("the lines for a scene and for the code, complete, with their places"));
        let tags = reader.list(&table, "tags");
        let world = match table.get("world").map(|world| world.as_str().unwrap_or_default()) {
            None => World::Any,
            Some(word) => WORLDS.iter().find(|(name, _)| *name == word).map_or_else(
                || {
                    let known = WORLDS.map(|(name, _)| name);
                    reader.flaw("world", format!("there is no world `{word}`"), closest(word, &known));
                    World::Any
                },
                |(_, world)| *world,
            ),
        };
        let needs = reader.list(&table, "needs");
        let made = reader.text(&table, "made", "");
        let picture = Self::picture(&mut reader, &table, folder);
        let from = Self::others(&mut reader, &table);
        let mut kit = Self {
            name,
            folder: folder.to_owned(),
            about,
            tags,
            world,
            needs,
            usage,
            picture,
            from,
            made,
            features: Vec::new(),
            cost: None,
        };
        kit.features = kit.wanted(&mut reader, &table);
        if !broken {
            kit.look_at_files(&mut reader);
        }
        let mut flaws = reader.flaws;
        kit.cost = kit.measured(&mut flaws);
        (kit, flaws)
    }

    fn picture(reader: &mut Reader, table: &Table, folder: &Path) -> Picture {
        let empty = Table::new();
        let own = match table.get("picture") {
            Some(Value::Table(own)) => own,
            Some(_) => {
                reader.flaw("picture", "`picture` has to be a table".into(), "write [picture], and `scene` below it");
                &empty
            }
            None => &empty,
        };
        reader.known(own, " in `[picture]`", &["scene", "script", "view"]);
        let has = |name: &str| folder.join("demo").join(name).is_file();
        let is_start = folder.parent().is_some_and(|group| group.ends_with(START));
        let scene = match reader.text(own, "scene", "") {
            // A piece with code is shown by its own small game.
            none if none.is_empty() => (!has("demo.rs") && !is_start).then(|| "demo".to_owned()),
            scene => {
                if !has(&format!("{scene}.toml")) {
                    let scenes: Vec<String> = files_in(&folder.join("demo"))
                        .into_iter()
                        .filter_map(|(path, _)| path.strip_suffix(".toml").map(str::to_owned))
                        .collect();
                    let known: Vec<&str> = scenes.iter().map(String::as_str).collect();
                    reader.flaw("scene", format!("there is no demo/{scene}.toml"), closest(&scene, &known));
                }
                Some(scene)
            }
        };
        let view = reader.text(own, "view", "");
        let view = if view.is_empty() { "game".into() } else { view };
        Picture { scene, script: reader.text(own, "script", ""), view }
    }

    fn others(reader: &mut Reader, table: &Table) -> Vec<From> {
        let Some(value) = table.get("from") else { return Vec::new() };
        let Some(list) = value.as_array() else {
            reader.flaw("from", "`from` has to be a list".into(), "write [[from]] with double brackets");
            return Vec::new();
        };
        const KEYS: [&str; 7] = ["files", "title", "author", "licence", "source", "date", "changed"];
        let mut all = Vec::new();
        for one in list {
            let Some(one) = one.as_table() else { continue };
            reader.known(one, " in `[[from]]`", &KEYS);
            let own = From {
                files: reader.list(one, "files"),
                title: reader.text(one, "title", "the name that its author gave it"),
                author: reader.text(one, "author", "who made it"),
                licence: reader.text(one, "licence", "CC0-1.0"),
                source: reader.text(one, "source", "the address of the page where the licence stands"),
                date: reader.text(one, "date", "when it was taken and the licence was read, such as 2026-12-24"),
                changed: reader.text(one, "changed", ""),
            };
            if own.files.is_empty() {
                reader.flaw("files", format!("nobody knows which files `{}` is", own.title), "files = [\"assets/..\"]");
            }
            if !own.licence.is_empty() && own.licence != "CC0-1.0" {
                let fix = "files of others are CC0-1.0 here, so that a game can do what it wants with them";
                reader.flaw("licence", format!("`{}` is no licence for a piece", own.licence), fix);
            }
            if !own.source.is_empty() && !own.source.starts_with("https://") {
                reader.flaw("source", format!("`{}` is no address", own.source), "it begins with https://");
            }
            let digits =
                |text: &str| text.bytes().map(|b| if b.is_ascii_digit() { b'0' } else { b }).collect::<Vec<_>>();
            if !own.date.is_empty() && digits(&own.date) != b"0000-00-00" {
                reader.flaw("date", format!("`{}` is no date", own.date), "write it as 2026-12-24");
            }
            all.push(own);
        }
        all
    }

    /// Everything in the folder has a place, and every file that is no text has an origin.
    fn look_at_files(&self, reader: &mut Reader) {
        let code = format!("src/{}.rs", self.short());
        let all = files_in(&self.folder);
        for (path, _) in &all {
            let own = ["kit.toml", "picture.jpg", "cost.toml", code.as_str()].contains(&path.as_str())
                || ["assets/", "demo/", "art/"].iter().any(|folder| path.starts_with(folder))
                || (path.starts_with("game/") && self.is_start());
            if own {
                continue;
            }
            let fix = match path.split('/').next() {
                Some("src") => format!("the code of a piece is one file: {code}"),
                Some("game") => "only a piece of the group `start` has a folder `game`".into(),
                _ => "assets/, src/, demo/, and art/ for what made the files".into(),
            };
            reader.flaw("", format!("nobody uses {path}"), fix);
        }
        for from in &self.from {
            for named in &from.files {
                if !all.iter().any(|(path, _)| covers(named, path)) {
                    let fix = "write its path in the folder of the piece, such as assets/models/knight.glb";
                    reader.flaw("files", format!("there is no file {named}"), fix);
                }
            }
        }
        let foreign = |path: &str| self.from.iter().flat_map(|from| &from.files).any(|named| covers(named, path));
        let copied = |path: &str| path.starts_with("assets/") || self.is_start() && path.starts_with("game/");
        let mut unknown =
            all.iter().map(|(path, _)| path).filter(|path| copied(path) && !is_text(path) && !foreign(path));
        if self.made.is_empty()
            && let Some(path) = unknown.next()
        {
            let more = match unknown.count() {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            let fix =
                "name it in [[from]] if somebody else made it, or say how it was made here: made = \"art/knight.py\"";
            reader.flaw("", format!("nobody knows the origin of {path}{more}"), fix);
        }
    }

    /// What the piece says, or else what its files and its code use.
    fn wanted(&self, reader: &mut Reader, table: &Table) -> Vec<&'static str> {
        if table.contains_key("features") {
            let mut found = Vec::new();
            for name in reader.list(table, "features") {
                match FEATURES.iter().find(|known| **known == name) {
                    Some(known) => found.push(*known),
                    None => reader.flaw("features", format!("there is no feature `{name}`"), closest(&name, &FEATURES)),
                }
            }
            return found;
        }
        let mut words = BTreeSet::new();
        for File { to, from } in self.files().into_iter().chain(self.game()) {
            let Ok(text) = std::fs::read_to_string(&from) else { continue };
            if to.ends_with(".rs") {
                // Comments talk about many things, and code can call its own things `turns` or `body`. It means a
                // component where it names the type, or has the name alone in a text, as in `json!({"body": {}})`.
                for line in text.lines().map(|line| line.split("//").next().unwrap_or_default()) {
                    let types = line.split(|c: char| !c.is_alphanumeric() && c != '_');
                    words.extend(types.filter(|word| word.starts_with(char::is_uppercase)).map(str::to_owned));
                    let texts = line.split('"').skip(1).step_by(2);
                    let paths = texts.map(|text| text.split('/').next().unwrap_or_default().trim_start_matches('.'));
                    words.extend(paths.map(str::to_owned));
                }
            } else if (to.contains("prefabs/") || to.contains("scenes/")) && to.ends_with(".toml") {
                keys(&text.parse::<Table>().map(Value::Table).unwrap_or(Value::Boolean(false)), &mut words);
            }
        }
        // A piece can say names of the other world, such as a word that it looks for. One for both has the features of
        // both, and a game needs those of its own world.
        let [space, flat] = [World::Flat, World::Space].map(|other| self.world != other);
        let has = |flat: bool, name: &str| words.contains(&if flat { format!("{name}2") } else { name.to_owned() });
        // `solid` belongs to both, and the piece says which world it is in.
        let solid = words.contains("solid");
        let space =
            space && (BODIES.iter().chain(&CODE).any(|name| has(false, name)) || solid && self.world == World::Space);
        let flat = flat && BODIES.iter().chain(&CODE).filter(|name| **name != "Navigation").any(|name| has(true, name))
            || solid && self.world == World::Flat;
        FEATURES.into_iter().zip([space, flat]).filter(|(_, needed)| *needed).map(|(name, _)| name).collect()
    }

    fn measured(&self, flaws: &mut Vec<Flaw>) -> Option<Cost> {
        let text = std::fs::read_to_string(self.folder.join("cost.toml")).ok()?;
        let table = text.parse::<Table>().ok().filter(|table| {
            let whole = |key: &str| table.get(key).is_none_or(|n| n.as_integer().is_some_and(|n| n >= 0));
            whole("triangles") && whole("draws") && table.get("draw").is_some_and(Value::is_float)
        });
        let Some(table) = table else {
            let place = format!("kits/{}/cost.toml", self.name);
            let fix = format!("nobody writes this by hand: cargo run -p kits -- --pictures {}", self.name);
            flaws.push(Flaw { place, cause: "this is no measurement".into(), fix });
            return None;
        };
        let whole = |key: &str| table.get(key).and_then(Value::as_integer).and_then(|n| u64::try_from(n).ok());
        Some(Cost {
            triangles: whole("triangles"),
            draws: whole("draws"),
            draw: table.get("draw").and_then(Value::as_float).unwrap_or(0.),
            on: table.get("on").and_then(Value::as_str).unwrap_or_default().to_owned(),
        })
    }

    pub fn group(&self) -> &str {
        self.name.split('/').next().unwrap_or_default()
    }
    /// The name without its group.
    pub fn short(&self) -> &str {
        self.name.rsplit('/').next().unwrap_or_default()
    }
    /// How its code is called in a game: `kit::knight`.
    pub fn module(&self) -> String {
        self.short().replace('-', "_")
    }
    pub fn is_start(&self) -> bool {
        self.group() == START
    }
    pub fn code(&self) -> Option<PathBuf> {
        Some(self.folder.join("src").join(format!("{}.rs", self.short()))).filter(|file| file.is_file())
    }
    pub fn picture_file(&self) -> PathBuf {
        self.folder.join("picture.jpg")
    }

    /// What a game gets.
    pub fn files(&self) -> Vec<File> {
        let assets = files_in(&self.folder.join("assets")).into_iter();
        let mut files: Vec<File> = assets.map(|(path, from)| File { to: format!("assets/{path}"), from }).collect();
        files.extend(self.code().map(|from| File { to: code_at(&self.module()), from }));
        files.sort();
        files
    }
    /// What a new game gets that begins with this piece. As in the templates, the ending `.template` keeps cargo from
    /// taking a `Cargo.toml` for its own.
    pub fn game(&self) -> Vec<File> {
        let files = files_in(&self.folder.join("game")).into_iter();
        files
            .map(|(path, from)| File { to: path.strip_suffix(".template").unwrap_or(&path).to_owned(), from })
            .collect()
    }
}

/// Where the code of a piece lies in a game.
pub fn code_at(module: &str) -> String {
    format!("src/kit/{module}.rs")
}

/// Whether this code has components to tell the world about.
pub fn has_types(code: &str) -> bool {
    code.lines().any(|line| line.starts_with("pub fn types("))
}

/// A file, or a folder with it.
fn covers(named: &str, path: &str) -> bool {
    let named = named.trim_end_matches('/');
    path.strip_prefix(named).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn keys(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Table(table) => {
            for (key, value) in table {
                out.insert(key.clone());
                keys(value, out);
            }
        }
        Value::Array(list) => list.iter().for_each(|value| keys(value, out)),
        _ => {}
    }
}

/// One line of `CREDITS.md`.
pub fn credit(name: &str, from: &From) -> String {
    let changed = if from.changed.is_empty() { String::new() } else { format!(" Changed: {}.", from.changed) };
    format!(
        "- {name}: \"{}\" by {}, {}, <{}>, taken {}.{changed}",
        from.title, from.author, from.licence, from.source, from.date
    )
}

/// All pieces in the folder `kits`, by name, and what is wrong with them: also with what they are to each other.
pub fn all(kits: &Path) -> (Vec<Kit>, Vec<Flaw>) {
    let folders = |folder: &Path| {
        let items = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut folders: Vec<PathBuf> = items.map(|item| item.path()).filter(|path| path.is_dir()).collect();
        folders.sort();
        folders
    };
    let (mut found, mut flaws) = (Vec::new(), Vec::new());
    for folder in folders(kits).iter().flat_map(|group| folders(group)) {
        if folder.join("kit.toml").is_file() {
            let (kit, own) = Kit::read(&folder);
            found.push(kit);
            flaws.extend(own);
        }
    }
    let names: Vec<&str> = found.iter().map(|kit| kit.name.as_str()).collect();
    let mut owners: BTreeMap<String, &str> = BTreeMap::new();
    for kit in &found {
        let place = format!("kits/{}/kit.toml", kit.name);
        for need in kit.needs.iter().filter(|need| !names.contains(&need.as_str())) {
            let cause = format!("it needs `{need}`, and there is no such piece");
            flaws.push(Flaw { place: place.clone(), cause, fix: closest(need, &names) });
        }
        for file in kit.files() {
            // Some systems do not tell `A` from `a`.
            if let Some(other) = owners.insert(file.to.to_lowercase(), &kit.name) {
                let cause = format!("{} belongs to {other} too", file.to);
                flaws.push(Flaw { place: place.clone(), cause, fix: "name files after the piece".into() });
            }
        }
    }
    (found, flaws)
}

/// The pieces with these names and everything that they need, each once, needs first.
pub fn with_needs<'a>(kits: &'a [Kit], names: &[String]) -> Vec<&'a Kit> {
    fn visit<'a>(kits: &'a [Kit], name: &str, seen: &mut BTreeSet<String>, out: &mut Vec<&'a Kit>) {
        let Some(kit) = kits.iter().find(|kit| kit.name == name) else { return };
        if seen.insert(name.to_owned()) {
            kit.needs.iter().for_each(|need| visit(kits, need, seen, out));
            out.push(kit);
        }
    }
    let (mut seen, mut out) = (BTreeSet::new(), Vec::new());
    names.iter().for_each(|name| visit(kits, name, &mut seen, &mut out));
    out
}
