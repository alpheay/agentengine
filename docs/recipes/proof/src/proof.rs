//! Plays a recipe.
use crate::kit_files as kit;
use crate::problem::Problem;
use crate::recipes::{ENGINE, Parts, new_game, recipe, template};
use crate::step::{self, Action, Step};
use agentengine_game::{Game, Play};
use agentengine_reflect::{Reader, Reflect, find};
use agentengine_remote::{Compare, Meant};
use recipe::Recipe;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

type Result<T> = std::result::Result<T, String>;

/// What the pieces are, read once for all tests.
fn pieces() -> &'static [kit::Kit] {
    static ALL: OnceLock<Vec<kit::Kit>> = OnceLock::new();
    ALL.get_or_init(|| kit::all(&Path::new(ENGINE).join("kits")).0)
}

pub fn read(name: &str) -> (Recipe, Parts) {
    let text = fs::read_to_string(Path::new(ENGINE).join(format!("docs/recipes/{name}.md"))).unwrap();
    let recipe = Recipe::read(name, &text).unwrap_or_else(|(line, cause)| panic!("line {line}: {cause}"));
    let parts = Parts::of(&recipe).unwrap_or_else(|cause| panic!("{cause}"));
    (recipe, parts)
}

/// The game of a recipe has what it promises.
#[track_caller]
pub fn prove<G: Game>(name: &str) {
    let (recipe, parts) = read(name);
    let folder = lay(&recipe, &parts).unwrap_or_else(|cause| panic!("docs/recipes/{name}.md: {cause}"));
    for script in &parts.scripts {
        let scene = Some(script.place.as_str()).filter(|scene| !scene.is_empty());
        let mut play = Play::<G>::in_folder(&folder, 1, scene).unwrap_or_else(|fault| panic!("{name}: {fault}"));
        let steps = step::script(&script.text, script.line).unwrap_or_else(|problem| panic!("{name}: {problem}"));
        let mut script = Script { game: &mut play, name, values: BTreeMap::new(), sent: false, held: 0 };
        let done = script.play(&steps);
        let held = script.held;
        let faults: Vec<String> =
            play.log().into_iter().filter(|line| line.starts_with("error") || line.starts_with("warn")).collect();
        assert!(faults.is_empty(), "docs/recipes/{name}.md:\n{}", faults.join("\n"));
        done.unwrap_or_else(|cause| panic!("docs/recipes/{name}.md:{cause}\n{}", play.log().join("\n")));
        assert!(held > 0, "docs/recipes/{name}.md: its script expects nothing");
        play.check().unwrap_or_else(|fault| panic!("docs/recipes/{name}.md: {fault}"));
    }
}

/// Make the folder of the game: that of a new game, the pieces that the recipe adds, and its own files.
fn lay(recipe: &Recipe, parts: &Parts) -> Result<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(".x").join(&recipe.name);
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (path, file) in kit::files_in(&new_game(recipe, "assets")) {
        files.insert(format!("assets/{path}"), fs::read(file).map_err(|e| e.to_string())?);
    }
    let mut copies: BTreeMap<String, PathBuf> = BTreeMap::new();
    for add in &recipe.adds {
        if !pieces().iter().any(|piece| piece.name == *add) {
            return Err(format!("there is no piece `{add}`"));
        }
    }
    let taken = kit::with_needs(pieces(), &recipe.adds);
    for piece in &taken {
        let world = piece.world.name();
        if world != "any" && world != template(recipe) {
            return Err(format!(
                "{} is for a game that is {world}, and the recipe is tried in one that is not",
                piece.name
            ));
        }
        copies.extend(
            piece.files().into_iter().filter(|file| file.to.starts_with("assets/")).map(|file| (file.to, file.from)),
        );
    }
    for part in &parts.code {
        for used in part.text.split("crate::kit::").skip(1) {
            let module = used.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or_default();
            if !module.is_empty() && module != "types" && !taken.iter().any(|piece| piece.module() == module) {
                return Err(format!("line {}: it uses `crate::kit::{module}`, and adds no such piece", part.line));
            }
        }
    }
    for part in &parts.files {
        let old = files.get(&part.place).map(|text| String::from_utf8_lossy(text).into_owned());
        let text = match old {
            Some(old) if part.place.ends_with(".toml") => {
                merged(&old, &part.text).map_err(|e| format!("line {}: {e}", part.line))?
            }
            _ => part.text.clone(),
        };
        files.insert(part.place.clone(), text.into_bytes());
    }
    let wanted: BTreeSet<&str> = files.keys().chain(copies.keys()).map(String::as_str).collect();
    for (path, file) in kit::files_in(&folder) {
        if path.starts_with("assets/") && !wanted.contains(path.as_str()) {
            let _ = fs::remove_file(file);
        }
    }
    for (path, text) in &files {
        let to = folder.join(path);
        if fs::read(&to).ok().as_ref() != Some(text) {
            parent(&to).and_then(|()| fs::write(&to, text)).map_err(|e| format!("{path}: {e}"))?;
        }
    }
    for (path, from) in copies.iter().filter(|(path, _)| !files.contains_key(*path)) {
        let to = folder.join(path);
        let (old, new) = (fs::metadata(&to), fs::metadata(from).map_err(|e| e.to_string())?);
        let same = |old: &fs::Metadata| old.len() == new.len() && old.modified().ok() >= new.modified().ok();
        if !old.is_ok_and(|old| same(&old)) {
            parent(&to).and_then(|()| fs::copy(from, &to).map(drop)).map_err(|e| format!("{path}: {e}"))?;
        }
    }
    Ok(folder)
}

fn parent(file: &Path) -> std::io::Result<()> {
    fs::create_dir_all(file.parent().unwrap_or(file))
}

/// Write the lines of a recipe into a scene that is there, as somebody would by hand: a table that exists gets them, or
/// goes after a comment "In place of the old one".
fn merged(old: &str, new: &str) -> Result<String> {
    fn put(into: &mut toml::Table, from: toml::Table) {
        for (key, value) in from {
            match (into.get_mut(&key), value) {
                (Some(toml::Value::Table(old)), toml::Value::Table(new)) => put(old, new),
                (_, value) => drop(into.insert(key, value)),
            }
        }
    }
    let read = |text: &str| text.parse::<toml::Table>().map_err(|e| e.to_string());
    let mut table = read(old)?;
    for part in new.split("# In place of the old one").skip(1) {
        let name = part.split_once("[entities.").and_then(|(_, rest)| rest.split_once(']')).map(|(name, _)| name);
        let old = table.get_mut("entities").and_then(toml::Value::as_table_mut).zip(name);
        old.and_then(|(all, name)| all.remove(name)).ok_or("there is no old one that it takes the place of")?;
    }
    put(&mut table, read(new)?);
    toml::to_string(&table).map_err(|e| e.to_string())
}

/// All that a script does with a game, without its type, so that the rest is compiled once.
trait Player {
    fn tick(&mut self);
    fn key(&mut self, name: &str, down: bool) -> Result<()>;
    fn axis(&mut self, name: &str, value: f64) -> Result<()>;
    fn send(&mut self, command: &Value) -> Result<()>;
    fn set(&mut self, path: &str, value: Value) -> Result<()>;
    fn act(&mut self, path: &str, act: &str, value: Value) -> Result<()>;
    fn point(&mut self, x: f32, y: f32);
    fn find(&self, path: &str) -> Result<Vec<(String, Value)>>;
    fn picture(&mut self, file: &Path, view: &str) -> Result<()>;
}

impl<G: Game> Player for Play<G> {
    fn tick(&mut self) {
        self.step(1);
    }
    fn key(&mut self, name: &str, down: bool) -> Result<()> {
        if down {
            self.hold(name)
        } else {
            self.release(name)
        };
        Ok(())
    }
    fn axis(&mut self, name: &str, value: f64) -> Result<()> {
        Play::axis(self, name, value);
        Ok(())
    }
    fn send(&mut self, command: &Value) -> Result<()> {
        let mut reader = Reader::strict();
        if let Some(world) = self.game().world() {
            reader = reader.give(world.names());
        }
        let made = G::Command::from_value(command, &mut reader);
        reader.finish().map_err(|fault| fault.to_string())?;
        Play::send(self, made.ok_or("this is no command")?);
        Ok(())
    }
    fn set(&mut self, path: &str, value: Value) -> Result<()> {
        Play::set(self, path, value).map_err(|fault| fault.to_string())
    }
    fn act(&mut self, path: &str, act: &str, value: Value) -> Result<()> {
        Play::act(self, path, act, value).map(drop).map_err(|fault| fault.to_string())
    }
    fn point(&mut self, x: f32, y: f32) {
        Play::point(self, x, y);
    }
    fn find(&self, path: &str) -> Result<Vec<(String, Value)>> {
        find(self.game(), path).map_err(|fault| fault.to_string())
    }
    fn picture(&mut self, file: &Path, view: &str) -> Result<()> {
        self.shot_of(file, view).map_err(|fault| fault.to_string())
    }
}

fn gone(compare: Compare, cause: String) -> std::result::Result<(), String> {
    if compare == Compare::Gone { Ok(()) } else { Err(cause) }
}

struct Script<'a> {
    game: &'a mut dyn Player,
    name: &'a str,
    values: BTreeMap<String, Value>,
    /// A command waits for the next tick.
    sent: bool,
    /// How many expectations have held.
    held: usize,
}

impl Script<'_> {
    fn play(&mut self, steps: &[Step]) -> Result<()> {
        for step in steps {
            self.one(&step.action).map_err(|cause| format!("{}: `{}`: {cause}", step.line, step.text))?;
        }
        Ok(())
    }

    fn ticks(&mut self, count: u64) -> Result<()> {
        for _ in 0..count {
            self.game.tick();
            self.sent = false;
        }
        Ok(())
    }

    /// What a value is that `let` has kept.
    fn meant(&self, value: &str) -> Result<String> {
        match value.strip_prefix('$') {
            Some(name) => Ok(self.values.get(name).ok_or(format!("nobody has kept `${name}`"))?.to_string()),
            None => Ok(value.to_owned()),
        }
    }

    /// Whether it is so, or what is there instead. As in the server: `until` is content with one of many, `expect` wants all.
    fn fits(&self, path: &str, compare: Compare, value: &str, one: bool) -> Result<std::result::Result<(), String>> {
        let found = match self.game.find(path) {
            // It can go away, and come back.
            Err(cause) if compare == Compare::Gone || one => return Ok(gone(compare, cause)),
            found => found?,
        };
        if found.is_empty() {
            return Ok(gone(compare, "nothing is there".into()));
        }
        let meant = Meant { text: self.meant(value)?, variant: true };
        let mut wrong = None;
        for (path, value) in &found {
            match meant.fits(compare, value)? {
                true if one => return Ok(Ok(())),
                true => {}
                false => wrong = Some(format!("{path} = {value}")),
            }
        }
        Ok(wrong.map_or(Ok(()), Err))
    }

    fn one(&mut self, action: &Action) -> Result<()> {
        let text = |problem: Problem| problem.to_string();
        match action {
            Action::Step { count, .. } => self.ticks(*count)?,
            Action::Until { path, compare, value, max, .. } => {
                let mut left = *max;
                loop {
                    let now = self.fits(path, *compare, value, true)?;
                    match now {
                        Ok(()) if !self.sent => break,
                        Err(what) if left == 0 => return Err(format!("not within {max} ticks: {what}")),
                        _ => self.ticks(1)?,
                    }
                    left = left.saturating_sub(1);
                }
                self.held += 1;
            }
            Action::Expect { path, compare, value, within } => {
                match within {
                    None => self.fits(path, *compare, value, false)??,
                    Some(far) => {
                        let wanted: f64 = self.meant(value)?.parse().map_err(|_| format!("`{value}` is no number"))?;
                        for (path, value) in self.game.find(path)? {
                            let near = value.as_f64().is_some_and(|value| (value - wanted).abs() <= *far);
                            near.then_some(()).ok_or(format!("{path} = {value}"))?;
                        }
                    }
                }
                self.held += 1;
            }
            Action::State { paths, .. } => {
                for path in paths {
                    (!self.game.find(path)?.is_empty()).then_some(()).ok_or(format!("nothing is at `{path}`"))?;
                }
            }
            Action::Set { path, text: word } => {
                let value = crate::words::json(word).map_err(text)?;
                self.game.set(path, value)?;
            }
            Action::Send { command, count } => {
                for _ in 0..count.unwrap_or(0) {
                    self.game.send(command)?;
                    self.ticks(1)?;
                }
                if count.is_none() {
                    self.game.send(command)?;
                    self.sent = true;
                }
            }
            Action::Let { name, path } => {
                let found = self.game.find(path)?;
                let (_, value) = found.into_iter().next().ok_or(format!("nothing is at `{path}`"))?;
                self.values.insert(name.clone(), value);
            }
            Action::Repeat { count, steps } => {
                for _ in 0..*count {
                    self.play(steps)?;
                }
            }
            Action::Motion { steps, .. } | Action::Trace { steps, .. } => self.play(steps)?,
            Action::Press { name, count } => {
                self.game.key(name, true)?;
                self.ticks(*count)?;
                self.game.key(name, false)?;
            }
            Action::Call { verb, args } => match verb.as_str() {
                "hold" => self.game.key(args["name"].as_str().unwrap_or_default(), true)?,
                "release" => self.game.key(args["name"].as_str().unwrap_or_default(), false)?,
                "axis" => {
                    self.game.axis(args["name"].as_str().unwrap_or_default(), args["value"].as_f64().unwrap_or(0.))?
                }
                "act" => {
                    let part = |key: &str| args[key].as_str().unwrap_or_default().to_owned();
                    self.game.act(&part("path"), &part("act"), args["value"].clone())?;
                    self.sent = true;
                }
                "input" if args["kind"] == "pointer" => {
                    let side = |key: &str| args[key].as_f64().unwrap_or(0.) as f32;
                    self.game.point(side("x"), side("y"));
                }
                // They only show something.
                "ui" | "inspect" | "controls" | "describe" => {}
                other => return Err(format!("the proof cannot do `{other}` yet: see docs/recipes/proof/src/proof.rs")),
            },
            // With PICTURES=folder everybody can look at all recipes.
            Action::Shot { view, .. } => {
                if let Some(folder) = std::env::var_os("PICTURES") {
                    let view = view.as_str().unwrap_or("game");
                    let file = PathBuf::from(folder).join(format!("{}.png", self.name));
                    self.game.picture(&file, view)?;
                }
            }
            Action::Log { .. } | Action::Stats { .. } => {}
            other => return Err(format!("the proof cannot do {other:?} yet: see docs/recipes/proof/src/proof.rs")),
        }
        Ok(())
    }
}
