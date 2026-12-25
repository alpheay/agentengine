//! Values that a person changes while the game runs, until they are written to the files that they come from. The panel
//! in the window and the verb `tune` do the same things here. Nothing is written before somebody saves.
mod code;
mod dials;
mod page;
mod panel;
mod rows;
mod verb;

pub use panel::Panel;

use crate::base::shown;
use crate::game::Game;
use crate::session::Session;
use agentengine_core::{Fault, Reload, Result};
use agentengine_reflect::{Reader, Reflect, Shape, Shapes, TypeKind, Value, closest, json, same_name, write_value};
use agentengine_scene::{Home, Origin, Reach, notes_of_text, put_text, read_text};
use agentengine_world::{Entity, Names, World};
use rows::{Like, Maker, Row, join, numbers, same, value_at};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

/// Where a value is while the game runs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Spot {
    /// An entity by its label, and the path from there: `health/most`.
    Entity(String, String),
    /// A file from the folder of the game, and the path in it.
    File(String, String),
    /// Any other part of the state.
    State(String),
}

impl fmt::Display for Spot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entity(one, inside) | Self::File(one, inside) if inside.is_empty() => write!(f, "{one}"),
            Self::Entity(one, inside) | Self::File(one, inside) => write!(f, "{}", join(one, inside)),
            Self::State(path) => write!(f, "{path}"),
        }
    }
}

impl Spot {
    fn inside(&self) -> &str {
        match self {
            Self::Entity(_, inside) | Self::File(_, inside) | Self::State(inside) => inside,
        }
    }
    /// The same place with another path from the entity or the file.
    fn with(&self, inside: &str) -> Self {
        match self {
            Self::Entity(one, _) => Self::Entity(one.clone(), inside.into()),
            Self::File(one, _) => Self::File(one.clone(), inside.into()),
            Self::State(_) => Self::State(inside.into()),
        }
    }
}

/// Where a changed value goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// Into a scene or a prefab. The first is where it comes from, the later ones count for fewer entities.
    Scene(Vec<Home>),
    /// Into the file that it is a part of.
    File,
    /// Only a program can say it, for this reason.
    Code(String),
}

/// What is different from the files.
#[derive(Clone, Debug)]
pub struct Change {
    pub spot: Spot,
    pub before: Value,
    pub now: Value,
    pub like: Like,
    pub source: Source,
    /// Which of the places in [`Source::Scene`], once somebody has said it.
    pub home: Option<usize>,
    /// All entities that have the value, with what they had before.
    among: BTreeMap<String, Value>,
    /// Why it could not be saved.
    pub fault: Option<Fault>,
}

impl Change {
    pub fn homes(&self) -> &[Home] {
        if let Source::Scene(homes) = &self.source { homes } else { &[] }
    }
    /// The place counts for others too, so somebody has to say whether they are meant.
    pub fn is_open(&self) -> bool {
        let shared = |home: &Home| home.entities.len() > 1 || matches!(home.reach, Reach::Shared(_));
        self.home.is_none() && self.homes().len() > 1 && shared(&self.homes()[0])
    }
    fn wide(&self) -> Option<&Home> {
        self.homes().get(self.home?).filter(|home| home.entities.len() > 1)
    }
}

/// A change that was written to a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub path: String,
    pub before: Value,
    pub now: Value,
    pub like: Like,
    pub file: String,
    /// 0 if the file does not have to say it any more.
    pub line: u32,
    /// Whom it counts for.
    pub reach: String,
}

/// For undo.
#[derive(Clone, Debug, PartialEq)]
struct Edit {
    spot: Spot,
    from: Value,
    to: Value,
}

/// A TOML file with values: a tuning table, or an effect, a graph, a piece of music, a decal, the clips of an image.
struct Draft {
    /// `None` for a file below `assets`, which the library reads.
    table: Option<&'static dyn Reload>,
    /// As it is on the disk, and as the game runs with it.
    disk: String,
    text: String,
    seen: Option<SystemTime>,
    notes: BTreeMap<String, String>,
    value: Value,
    /// The game has not taken over the text yet.
    waits: bool,
}

/// What came of a save.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub saved: Vec<Saved>,
    pub faults: Vec<Fault>,
    /// These count for several entities, and nobody has said which are meant.
    pub open: usize,
    /// These come from the program.
    pub code: usize,
}

/// A type with all the types in it, if somebody knows it.
type Known = (Option<Shape>, Shapes);

#[derive(Default)]
pub struct Tune {
    pub changes: Vec<Change>,
    edits: Vec<Edit>,
    undone: Vec<Edit>,
    /// The last edit goes on, as long as somebody drags.
    drags: bool,
    /// Everything is as it was before, to compare.
    pub before: bool,
    drafts: BTreeMap<String, Draft>,
    /// The types of components and files. To describe one costs more than everything else on a page.
    types: RefCell<BTreeMap<String, Rc<Known>>>,
    pub saved: Vec<Saved>,
    pub dials: dials::Dials,
    pub(crate) looked: Option<Instant>,
    /// The first value that was changed since a recording began.
    pub recorded: Option<String>,
    applied: Option<Instant>,
    written: Option<String>,
}

/// How often files and entities are looked at.
const OFTEN: Duration = Duration::from_millis(200);
/// Reading an effect or a graph again costs more than a frame.
const TEXTS: Duration = Duration::from_millis(80);

const ASSETS: &str = "assets/";

impl Tune {
    /// All files with values, from the folder of the game.
    pub fn files<G: Game>(&self, session: &Session<G>) -> Vec<String> {
        let folder = &session.base().folder;
        let tables = session.settings.tables.iter().map(|table| table.path().to_owned());
        let mut all: Vec<String> =
            tables.filter(|path| path.ends_with(".toml") && folder.join(path).is_file()).collect();
        all.extend(session.base().library.drafts().into_iter().map(|path| format!("{ASSETS}{path}")));
        all
    }

    /// `hero/health/most`, `hero.health.most`, `tune.toml/run`, a field of the state, or a prefab instead of an entity.
    /// The answer also says whether the prefab was meant.
    pub fn find<G: Game>(&mut self, session: &Session<G>, path: &str) -> Result<(Spot, bool)> {
        let path = path.trim().trim_matches('/');
        if path.is_empty() {
            return Err(Fault::new("a path is missing").fix("such as `hero/health/most` or `tune.toml/run`"));
        }
        let files = self.files(session);
        for file in &files {
            let short = file.strip_prefix(ASSETS).unwrap_or(file);
            for name in [file.as_str(), short] {
                let rest = path.strip_prefix(name).filter(|rest| rest.is_empty() || rest.starts_with(['/', ':']));
                if let Some(rest) = rest {
                    let spot = Spot::File(file.clone(), rest.trim_start_matches(['/', ':']).into());
                    return self.exact(session, &spot).map(|spot| (spot, false));
                }
            }
        }
        if path.split('/').any(|step| step.ends_with(".toml")) {
            let name = path.split_inclusive('/').scan(false, |end, step| {
                let go = !*end;
                *end |= step.trim_end_matches('/').ends_with(".toml");
                go.then_some(step)
            });
            let name = name.collect::<String>().trim_end_matches('/').to_owned();
            let fix = closest(&name, files.iter().map(String::as_str));
            return Err(Fault::new(format!("`{name}` is no file with values of this game")).fix(fix));
        }
        if let Some(world) = session.world() {
            // The world is a part of the state, and whoever has read that may give the whole path.
            let place = crate::brief::place(&session.state.game, world).unwrap_or_default();
            let inner = path.strip_prefix(place.as_str()).map(|rest| rest.trim_start_matches('/'));
            for path in [Some(path), inner.filter(|rest| !rest.is_empty())].into_iter().flatten() {
                if let Some((entity, rest, every)) = entity_of(session, world, path) {
                    return self.exact(session, &Spot::Entity(entity, rest)).map(|spot| (spot, every));
                }
            }
        }
        let state = Spot::State(path.to_owned());
        if self.value(session, &state).is_some() {
            return Ok((state, false));
        }
        let names = session.world().into_iter().flat_map(|world| {
            world.entities().filter_map(|entity| world.name(entity)).map(str::to_owned).collect::<Vec<_>>()
        });
        let first = path.split(['/', '.']).next().unwrap_or(path);
        let names: Vec<String> = names.chain(files).collect();
        let fix = closest(first, names.iter().map(String::as_str));
        Err(Fault::new(format!("there is no entity, file or part of the state `{first}`")).fix(fix))
    }

    /// With the names as they are written in the code: `third-person` is `third_person`.
    fn exact<G: Game>(&mut self, session: &Session<G>, spot: &Spot) -> Result<Spot> {
        let mut done = String::new();
        for step in spot.inside().split('/').filter(|step| !step.is_empty()) {
            let whole = self.value(session, &spot.with(&done)).unwrap_or_default();
            let keys: Vec<String> = match &whole {
                Value::Object(map) => map.keys().cloned().collect(),
                Value::Array(list) => (0..list.len()).map(|i| i.to_string()).collect(),
                _ => Vec::new(),
            };
            let known = keys.iter().find(|key| *key == step).or_else(|| keys.iter().find(|key| same_name(key, step)));
            // A file does not have to say what has a default.
            let from_type = || self.fields(session, spot, &done).into_iter().find(|key| same_name(key, step));
            let Some(key) = known.cloned().or_else(from_type) else {
                let at = spot.with(&done).to_string();
                return Err(
                    Fault::new(format!("`{at}` has no `{step}`")).fix(closest(step, keys.iter().map(String::as_str)))
                );
            };
            done = join(&done, &key);
        }
        Ok(spot.with(&done))
    }
    fn fields<G: Game>(&self, session: &Session<G>, spot: &Spot, at: &str) -> Vec<String> {
        let Spot::File(file, _) = spot else { return Vec::new() };
        let rows = self.rows_of_file(session, file);
        fn keys(rows: &[Row], at: &str, found: &mut Vec<String>) {
            for row in rows {
                match row.path.rsplit_once('/').unwrap_or(("", &row.path)) {
                    (above, key) if above == at => found.push(key.into()),
                    _ => {}
                }
                if let rows::Kind::Group(rows) = &row.kind {
                    keys(rows, at, found);
                }
            }
        }
        let mut found = Vec::new();
        keys(&rows, at, &mut found);
        found
    }

    /// As it is now. For a file it is what the file says, with what the game has instead of what is left out.
    pub fn value<G: Game>(&mut self, session: &Session<G>, spot: &Spot) -> Option<Value> {
        match spot {
            Spot::Entity(name, inside) => {
                let world = session.world()?;
                let entity = world.find(name)?;
                if inside.is_empty() {
                    let all = world.component_names(entity).into_iter().filter(|name| *name != "origin");
                    return Some(Value::Object(all.map(|name| (name.to_owned(), Value::Null)).collect()));
                }
                let (component, rest) = inside.split_once('/').unwrap_or((inside, ""));
                let value = value_at(&world.component(entity, component)?.to_value(), rest).cloned()?;
                // `3v0` means nothing to a person, and something else after a restart.
                let is_entity = |row: Row| row.path == rest && row.kind == rows::Kind::Entity;
                let named = name_of(world, &value);
                let named = named.filter(|_| flat(self.rows_of(session, name, component)).into_iter().any(is_entity));
                Some(named.unwrap_or(value))
            }
            Spot::File(file, inside) => {
                self.open(session, file).ok()?;
                if let Some(value) = value_at(&self.drafts.get(file)?.value, inside) {
                    return Some(value.clone());
                }
                fn search(rows: Vec<Row>, path: &str) -> Option<Value> {
                    rows.into_iter().find_map(|row| match row.kind {
                        _ if row.path == path => Some(row.value),
                        rows::Kind::Group(rows) => search(rows, path),
                        _ => None,
                    })
                }
                search(self.rows_of_file(session, file), inside)
            }
            Spot::State(path) => {
                agentengine_reflect::find(&session.state.game, path).ok()?.pop().map(|(_, value)| value)
            }
        }
    }

    fn open<G: Game>(&mut self, session: &Session<G>, file: &str) -> Result<()> {
        if self.drafts.contains_key(file) {
            return Ok(());
        }
        let place = session.base().folder.join(file);
        let disk = std::fs::read_to_string(&place).map_err(|e| Fault::from(e).at(file, 0))?;
        let table = session.settings.tables.iter().copied().find(|table| table.path() == file);
        let (seen, text) = (changed(&place), disk.clone());
        let mut draft = Draft { table, disk, text, seen, notes: BTreeMap::new(), value: Value::Null, waits: false };
        draft.read().map_err(|fault| Fault { file: file.into(), ..fault })?;
        self.drafts.insert(file.into(), draft);
        Ok(())
    }

    /// The fields of a component, with their comments.
    pub fn rows_of<G: Game>(&self, session: &Session<G>, entity: &str, component: &str) -> Vec<Row> {
        let found = session.world().and_then(|world| Some((world, world.find(entity)?)));
        let Some((world, entity)) = found else { return Vec::new() };
        let Some(value) = world.component(entity, component).map(Reflect::to_value) else { return Vec::new() };
        let known = self.known(component, || {
            let mut shapes = Shapes::default();
            (world.types().shape(component, &mut shapes), shapes)
        });
        let mut rows = Maker { shapes: &known.1, notes: &BTreeMap::new() }.rows(&value, known.0.as_ref());
        name_entities(&mut rows, world);
        rows
    }
    fn known(&self, name: &str, make: impl FnOnce() -> Known) -> Rc<Known> {
        let found = self.types.borrow().get(name).cloned();
        found.unwrap_or_else(|| self.types.borrow_mut().entry(name.into()).or_insert(Rc::new(make())).clone())
    }

    /// The values of a file that was opened.
    pub fn rows_of_file<G: Game>(&self, _: &Session<G>, file: &str) -> Vec<Row> {
        let Some(draft) = self.drafts.get(file) else { return Vec::new() };
        // The name of a file has a dot, and that of a component has none.
        let known = self.known(file, || {
            let known = draft.table.and_then(Reload::shape).and_then(|shape| shape.downcast::<(Shape, Shapes)>().ok());
            let known = known.map(|known| *known).or_else(|| shape_of(file));
            known.map_or_else(|| (None, Shapes::default()), |(shape, shapes)| (Some(shape), shapes))
        });
        let (shape, shapes) = &*known;
        let maker = Maker { shapes, notes: &draft.notes };
        // Only a table has to be whole. The others would show hundreds of fields that nobody has asked for.
        if draft.table.is_some() {
            return maker.rows(&draft.value, shape.as_ref());
        }
        let mut rows = maker.rows(&draft.value, None);
        if let Some(shape) = shape {
            explain(&mut rows, shape, shapes);
        }
        rows
    }

    /// One value with its limits.
    pub fn row<G: Game>(&mut self, session: &Session<G>, spot: &Spot) -> Option<Row> {
        fn search(rows: Vec<Row>, path: &str) -> Option<Row> {
            rows.into_iter().find_map(|row| match row.kind {
                // The kind of an enum has the same path as all of it.
                rows::Kind::Group(rows) => search(rows, path),
                _ => (row.path == path).then_some(row),
            })
        }
        let found = match spot {
            Spot::Entity(name, inside) => {
                let (component, rest) = inside.split_once('/').unwrap_or((inside, ""));
                search(self.rows_of(session, name, component), rest)
            }
            Spot::File(file, inside) => {
                self.open(session, file).ok()?;
                search(self.rows_of_file(session, file), inside)
            }
            Spot::State(_) => None,
        };
        found.or_else(|| {
            let value = self.value(session, spot)?;
            let maker = Maker { shapes: &Shapes::default(), notes: &BTreeMap::new() };
            let mut row = maker.rows(&json!({"x": value}), None).pop()?;
            let last = spot.inside().rsplit('/').next().unwrap_or_default();
            (row.path, row.name) = (spot.inside().into(), rows::spoken(last));
            Some(row)
        })
    }

    pub fn change(&self, spot: &Spot) -> Option<&Change> {
        self.changes.iter().find(|change| change.spot == *spot)
    }

    /// Change a value. All calls until [`settle`](Self::settle) that mean the same value are one step for undo.
    pub fn set<G: Game>(&mut self, session: &mut Session<G>, spot: &Spot, value: &Value) -> Result<()> {
        let (spot, value) = self.whole(session, spot, value);
        self.allowed(session)?;
        self.compare(session, false)?;
        let from = self.value(session, &spot).ok_or_else(|| gone(&spot))?;
        self.put(session, &spot, &value)?;
        let to = self.value(session, &spot).unwrap_or(value);
        let goes_on = self.drags && self.edits.last().is_some_and(|edit| edit.spot == spot);
        match self.edits.last_mut().filter(|_| goes_on) {
            Some(edit) => edit.to = to,
            None if same(&from, &to) => return Ok(()),
            None => self.edits.push(Edit { spot, from, to }),
        }
        self.drags = true;
        self.undone.clear();
        Ok(())
    }
    /// The next change is another step.
    pub fn settle(&mut self) {
        self.drags = false;
        // Dragged, and back again.
        if self.edits.last().is_some_and(|edit| same(&edit.from, &edit.to)) {
            self.edits.pop();
        }
    }

    /// One number of a position or a colour is a change of all of it.
    fn whole<G: Game>(&mut self, session: &Session<G>, spot: &Spot, value: &Value) -> (Spot, Value) {
        if let Some((above, last)) = spot.inside().rsplit_once('/')
            && let (Ok(i), Some(n)) = (last.parse::<usize>(), value.as_f64())
            && let Some(mut all) = self.value(session, &spot.with(above))
            && numbers(&all).is_some_and(|all| (2..=4).contains(&all.len()) && i < all.len())
        {
            all[i] = if value.is_number() { value.clone() } else { json!(n) };
            return (spot.with(above), all);
        }
        (spot.clone(), value.clone())
    }

    fn allowed<G: Game>(&self, session: &Session<G>) -> Result<()> {
        if session.is_played() {
            return Err(Fault::new("a recording is played, and a change would lead it somewhere else")
                .fix("wait for its end, or start the game without it"));
        }
        Ok(())
    }

    /// Bring a value into the game and keep account of what is different from before.
    fn put<G: Game>(&mut self, session: &mut Session<G>, spot: &Spot, value: &Value) -> Result<()> {
        let old = self.value(session, spot).ok_or_else(|| gone(spot))?;
        let known = self.changes.iter().position(|change| change.spot == *spot);
        let others: Vec<String> =
            known.and_then(|i| self.changes[i].wide()).map(|home| home.entities.clone()).unwrap_or_default();
        self.apply(session, spot, value)?;
        let now = self.value(session, spot).unwrap_or_else(|| value.clone());
        for other in &others {
            let other = Spot::Entity(other.clone(), spot.inside().into());
            if other != *spot {
                self.apply(session, &other, &now)?;
            }
        }
        match known {
            Some(i) if same(&self.changes[i].before, &now) => {
                // As at first, so there is nothing to save. The others get back what each of them had.
                let change = self.changes.remove(i);
                self.restore(session, &change);
            }
            Some(i) => (self.changes[i].now, self.changes[i].fault) = (now, None),
            None if same(&old, &now) => {}
            None => {
                let source = self.source(session, spot);
                let like = self.row(session, spot).map(|row| Like::of(&row.kind)).unwrap_or_default();
                self.changes.push(Change {
                    spot: spot.clone(),
                    before: old,
                    now,
                    like,
                    source,
                    home: None,
                    among: BTreeMap::new(),
                    fault: None,
                });
            }
        }
        Ok(())
    }
    fn restore<G: Game>(&mut self, session: &mut Session<G>, change: &Change) {
        for (other, before) in &change.among {
            let _ = self.apply(session, &Spot::Entity(other.clone(), change.spot.inside().into()), before);
        }
    }

    /// Why a recording does not lead to the present state: a value was changed meanwhile, or counts without being saved.
    pub fn astray(&self) -> Option<String> {
        let unsaved = self.changes.iter().find(|change| matches!(change.spot, Spot::File(..)));
        self.recorded.clone().or_else(|| Some(format!("{} was tuned and is not saved", unsaved?.spot)))
    }

    /// Only the game, without any account.
    fn apply<G: Game>(&mut self, session: &mut Session<G>, spot: &Spot, value: &Value) -> Result<()> {
        self.recorded.get_or_insert_with(|| format!("tune {spot} at tick {}", session.tick.0));
        match spot {
            Spot::Entity(name, inside) => {
                let base = session.state.base.clone();
                let world = session.state.game.world_mut().ok_or_else(|| {
                    Fault::new("this game does not give its world away").fix(
                        "add `fn world_mut(&mut self) -> Option<&mut World> { Some(&mut self.world) }` to `impl Game`",
                    )
                })?;
                let entity = world.find(name).ok_or_else(|| gone(spot))?;
                let (component, rest) = inside.split_once('/').unwrap_or((inside, ""));
                let before = world.copy_component(entity, component).ok_or_else(|| gone(spot))?;
                let steps: Vec<&str> = rest.split('/').filter(|step| !step.is_empty()).collect();
                let mut reader = Reader::strict();
                if value.is_string() {
                    let named = |entity| Some((world.name(entity)?.to_owned(), entity));
                    let names = Names(world.entities().filter_map(named).collect());
                    reader = reader.give(std::sync::Arc::new(names));
                }
                world.set_component(entity, component, &steps, value, &mut reader);
                if let Err(fault) = reader.finish() {
                    world.put(entity, &before);
                    return Err(fault);
                }
                if component == "terrain" || component == "scatter" {
                    crate::ground::settle(world, &base);
                }
                session.tuned();
            }
            Spot::File(file, inside) => {
                self.open(session, file)?;
                let Some(draft) = self.drafts.get_mut(file) else { return Err(gone(spot)) };
                let steps: Vec<&str> = inside.split('/').filter(|step| !step.is_empty()).collect();
                let (text, _) = put_text(&draft.text, &steps, value)?;
                check(session, file, draft.table, &text)?;
                draft.text = text;
                draft.read()?;
                // A table has it already.
                draft.waits = draft.table.is_none();
                session.tuned();
                self.take_over(session, draft_now(self.applied));
            }
            Spot::State(path) => {
                write_value(&mut session.state.game, path, value)?;
                session.tuned();
            }
        }
        Ok(())
    }

    /// Let the game run with the changed texts of files below `assets`, a few times a second.
    fn take_over<G: Game>(&mut self, session: &mut Session<G>, now: bool) {
        let library = session.base().library.clone();
        let mut texts = false;
        for (file, draft) in &mut self.drafts {
            if !draft.waits {
                continue;
            }
            match draft.table {
                Some(table) => {
                    draft.waits = false;
                    if let Err(faults) = table.replace(&draft.text) {
                        faults.into_iter().for_each(|fault| library.fault(fault));
                    }
                    session.edits += 1;
                }
                None if now => {
                    draft.waits = false;
                    texts = true;
                    let own = (draft.text != draft.disk).then(|| draft.text.clone());
                    library.draft(file.strip_prefix(ASSETS).unwrap_or(file), own);
                }
                None => {}
            }
        }
        if texts {
            library.refresh();
            session.edits += 1;
            self.applied = Some(Instant::now());
        }
    }

    fn source<G: Game>(&self, session: &Session<G>, spot: &Spot) -> Source {
        let Spot::Entity(name, inside) = spot else {
            return match spot {
                Spot::File(..) => Source::File,
                _ => Source::Code("it is a part of the state that the program begins with".into()),
            };
        };
        if cfg!(feature = "packaged") {
            return Source::Code("this is a build for players, whose files are in a pack".into());
        }
        let Some(world) = session.world() else { return Source::Code("there is no world".into()) };
        match session.base().scenes.homes(world, &join(name, inside)) {
            Ok(homes) => Source::Scene(homes),
            Err(fault) => Source::Code(fault.cause),
        }
    }

    /// Say for whom a change counts: the number of one of its [`homes`](Change::homes). The game shows it at once.
    pub fn choose<G: Game>(&mut self, session: &mut Session<G>, spot: &Spot, home: usize) -> Result<()> {
        self.compare(session, false)?;
        let Some(i) = self.changes.iter().position(|change| change.spot == *spot) else { return Err(gone(spot)) };
        if home >= self.changes[i].homes().len() {
            return Err(Fault::new(format!("`{spot}` has no such place")));
        }
        // Those that had the value only because of another choice get theirs back.
        let old = std::mem::take(&mut self.changes[i].among);
        self.restore(session, &Change { among: old, ..self.changes[i].clone() });
        self.changes[i].home = Some(home);
        self.spread(session, i)
    }
    /// All who get the value from the chosen place have it now too.
    fn spread<G: Game>(&mut self, session: &mut Session<G>, i: usize) -> Result<()> {
        let change = self.changes[i].clone();
        for other in change.wide().map(|home| home.entities.clone()).unwrap_or_default() {
            let spot = Spot::Entity(other.clone(), change.spot.inside().into());
            if spot == change.spot || change.among.contains_key(&other) {
                continue;
            }
            // Who has a value of its own keeps it, as it will when the files are read.
            if let Some(before) = self.value(session, &spot).filter(|own| same(own, &change.before)) {
                self.apply(session, &spot, &change.now)?;
                self.changes[i].among.insert(other, before);
            }
        }
        Ok(())
    }

    /// Show how it was before all changes, or how it is with them.
    pub fn compare<G: Game>(&mut self, session: &mut Session<G>, before: bool) -> Result<()> {
        if std::mem::replace(&mut self.before, before) == before {
            return Ok(());
        }
        self.settle();
        for change in self.changes.clone() {
            let others = change
                .among
                .iter()
                .map(|(name, before)| (Spot::Entity(name.clone(), change.spot.inside().into()), before.clone()));
            for (spot, old) in others.chain([(change.spot.clone(), change.before.clone())]) {
                // An entity can be gone by now.
                let _ = self.apply(session, &spot, if before { &old } else { &change.now });
            }
        }
        self.take_over(session, true);
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.edits.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }
    /// Take back the last step. Returns the path of its value.
    pub fn undo<G: Game>(&mut self, session: &mut Session<G>) -> Result<Option<String>> {
        self.settle();
        let Some(edit) = self.edits.pop() else { return Ok(None) };
        self.allowed(session)?;
        self.compare(session, false)?;
        self.put(session, &edit.spot, &edit.from)?;
        let path = edit.spot.to_string();
        self.undone.push(edit);
        Ok(Some(path))
    }
    pub fn redo<G: Game>(&mut self, session: &mut Session<G>) -> Result<Option<String>> {
        self.settle();
        let Some(edit) = self.undone.pop() else { return Ok(None) };
        self.allowed(session)?;
        self.compare(session, false)?;
        self.put(session, &edit.spot, &edit.to)?;
        let path = edit.spot.to_string();
        self.edits.push(edit);
        Ok(Some(path))
    }
    /// Bring one value back to what the file says. That is a step too.
    pub fn revert<G: Game>(&mut self, session: &mut Session<G>, spot: &Spot) -> Result<()> {
        let before = self.change(spot).map(|change| change.before.clone()).ok_or_else(|| {
            let all: Vec<String> = self.changes.iter().map(|change| change.spot.to_string()).collect();
            Fault::new(format!("`{spot}` was not changed"))
                .fix(closest(&spot.to_string(), all.iter().map(String::as_str)))
        })?;
        self.settle();
        self.set(session, spot, &before)?;
        self.settle();
        Ok(())
    }

    /// Write all changes to where they come from. `every` answers for all changes whether the place that several
    /// entities share is meant, or only the one that was changed.
    pub fn save<G: Game>(&mut self, session: &mut Session<G>, every: Option<bool>) -> Result<Report> {
        self.settle();
        self.compare(session, false)?;
        if cfg!(feature = "packaged") {
            return Err(Fault::new("a build for players has no files to write to")
                .fix("write the values down, or tune the game as it is developed"));
        }
        if let Some(every) = every {
            for i in 0..self.changes.len() {
                if self.changes[i].is_open() {
                    let last = self.changes[i].homes().len() - 1;
                    self.choose(session, &self.changes[i].spot.clone(), if every { 0 } else { last })?;
                }
            }
        }
        // The files as they are now, or the work of somebody else would be lost.
        session.reload_scenes().map_err(|mut faults| faults.swap_remove(0))?;
        self.look_at_files(session);
        let mut report = Report::default();
        let (types, first) = (session.base().types.clone(), session.base().scenes.clone());
        let mut scenes = (*first).clone();
        // The new texts by file, and what they were.
        let mut texts: BTreeMap<String, String> = BTreeMap::new();
        let mut done: Vec<(usize, Saved)> = Vec::new();
        for (i, change) in self.changes.iter_mut().enumerate() {
            change.fault = None;
            let (path, before, now) = (change.spot.to_string(), change.before.clone(), change.now.clone());
            let like = change.like;
            let saved = |file: String, line, reach| Saved { path, before, now, like, file, line, reach };
            let open = change.is_open();
            match (&change.source, &change.spot) {
                (Source::Code(_), _) => report.code += 1,
                (Source::Scene(_), _) if open => report.open += 1,
                (Source::Scene(homes), spot) => {
                    let home = &homes[change.home.unwrap_or(0).min(homes.len() - 1)];
                    match scenes.put(&types, home, spot.inside(), &change.now) {
                        Ok((next, put)) => {
                            let file = format!("{ASSETS}{}", put.written.path);
                            texts.insert(file.clone(), put.written.text);
                            scenes = next;
                            done.push((i, saved(file, put.line, home.to_string())));
                        }
                        Err(fault) => change.fault = Some(shown(fault)),
                    }
                }
                (Source::File, Spot::File(file, inside)) => {
                    let steps: Vec<&str> = inside.split('/').collect();
                    let disk = self.drafts.get(file).map(|draft| draft.disk.clone()).unwrap_or_default();
                    match put_text(texts.get(file).unwrap_or(&disk), &steps, &change.now) {
                        Ok((text, line)) => {
                            texts.insert(file.clone(), text);
                            done.push((i, saved(file.clone(), line, String::new())));
                        }
                        Err(fault) => change.fault = Some(fault.at(file.as_str(), 0)),
                    }
                }
                (Source::File, _) => {}
            }
            report.faults.extend(change.fault.clone());
        }
        let folder = session.base().folder.clone();
        let mut written: Vec<(PathBuf, String)> = Vec::new();
        let mut failed = None;
        for (file, text) in &texts {
            let place = folder.join(file);
            let result = std::fs::read_to_string(&place).and_then(|old| {
                written.push((place.clone(), old));
                replace(&place, text)
            });
            if let Err(e) = result {
                failed = Some(Fault::from(e).at(file.as_str(), 0));
                break;
            }
        }
        if failed.is_none()
            && let Err(mut faults) = session.reload_scenes()
        {
            failed = Some(faults.swap_remove(0));
        }
        if let Some(fault) = failed {
            for (place, old) in &written {
                let _ = replace(place, old);
            }
            let _ = session.reload_scenes();
            return Err(fault);
        }
        // From the last to the first, so that the numbers stay right.
        for (i, saved) in done.into_iter().rev() {
            self.changes.remove(i);
            report.saved.insert(0, saved);
        }
        for (file, draft) in &mut self.drafts {
            if let Some(text) = texts.get(file) {
                draft.disk.clone_from(text);
                draft.seen = changed(&folder.join(file));
                draft.waits = true;
            }
        }
        self.take_over(session, true);
        self.saved.extend(report.saved.iter().cloned());
        for one in &report.saved {
            session.note(&format!(
                "tuned {}: {} -> {}, {}:{}",
                one.path,
                one.like.told(&one.before),
                one.like.told(&one.now),
                one.file,
                one.line
            ));
        }
        self.write_down(session);
        Ok(report)
    }

    /// Entities that are made later get the changes too, and a scene that begins anew. It counts ticks and no seconds, so
    /// that the same changes always lead to the same state.
    pub fn stepped<G: Game>(&mut self, session: &mut Session<G>) {
        if !self.changes.is_empty() && session.tick.0.is_multiple_of(12) && !session.is_played() && !self.before {
            self.go_on(session);
        }
    }

    /// A file that somebody else changes, and the note of what has changed. A window calls it with every picture.
    pub fn tend<G: Game>(&mut self, session: &mut Session<G>) {
        if self.drafts.values().any(|draft| draft.waits) {
            self.take_over(session, draft_now(self.applied));
        }
        if self.looked.is_some_and(|looked| looked.elapsed() < OFTEN) {
            return;
        }
        self.looked = Some(Instant::now());
        if self.changes.is_empty() {
            return self.write_down(session);
        }
        self.look_at_files(session);
        if !self.drags {
            self.write_down(session);
        }
    }

    /// The game has loaded its scene again, or has made another wolf.
    fn go_on<G: Game>(&mut self, session: &mut Session<G>) {
        let spots: Vec<Spot> = self.changes.iter().map(|change| change.spot.clone()).collect();
        let entities = spots.iter().enumerate().filter(|(_, spot)| matches!(spot, Spot::Entity(..)));
        let living: Vec<(usize, Value)> =
            entities.filter_map(|(i, spot)| Some((i, self.value(session, spot)?))).collect();
        // A single value can also be brought back by a rule of the game. All of them at once is a new beginning.
        let anew = !living.is_empty() && living.iter().all(|(i, value)| same(value, &self.changes[*i].before));
        for (i, _) in living {
            let change = self.changes[i].clone();
            if anew {
                let _ = self.apply(session, &change.spot, &change.now);
                self.changes[i].among.clear();
            }
            // More of them can live by now, and with them the places that are worth a question.
            let Source::Scene(homes) = self.source(session, &change.spot) else { continue };
            let chosen = change.home.and_then(|home| change.homes().get(home));
            let is_it = |home: &Home, old: &Home| {
                (&home.file, &home.entity, &home.reach) == (&old.file, &old.entity, &old.reach)
            };
            self.changes[i].home = chosen.and_then(|old| homes.iter().position(|home| is_it(home, old)));
            self.changes[i].source = Source::Scene(homes);
            let _ = self.spread(session, i);
        }
    }

    /// Somebody else has written a file. The changes go into its new text.
    fn look_at_files<G: Game>(&mut self, session: &mut Session<G>) {
        let folder = session.base().folder.clone();
        for (file, draft) in &mut self.drafts {
            let place = folder.join(file);
            let now = changed(&place);
            if now == draft.seen {
                continue;
            }
            let Ok(disk) = std::fs::read_to_string(&place) else { continue };
            draft.seen = now;
            if disk == draft.disk {
                continue;
            }
            let mut text = disk.clone();
            for change in &self.changes {
                if let Spot::File(own, inside) = &change.spot
                    && own == file
                    && let Ok((new, _)) = put_text(&text, &inside.split('/').collect::<Vec<_>>(), &change.now)
                {
                    text = new;
                }
            }
            (draft.disk, draft.text) = (disk, text);
            // A half written file is read again when it is whole.
            draft.waits = draft.read().is_ok();
        }
        self.take_over(session, true);
    }

    /// Where the code says a value that no file has.
    pub fn code<G: Game>(&self, session: &Session<G>, change: &Change) -> Option<code::Line> {
        let folder = &session.base().folder;
        let steps: Vec<&str> = change.spot.inside().split('/').collect();
        let field = steps.iter().rev().find(|step| step.parse::<usize>().is_err())?;
        let kind = match (&change.spot, session.world()) {
            (Spot::Entity(..), Some(world)) => {
                let mut shapes = Shapes::default();
                kind_of(world.types().shape(steps[0], &mut shapes)?, &shapes, &steps[1..])?
            }
            (Spot::State(_), _) => {
                let mut shapes = Shapes::default();
                kind_of(G::describe(&mut shapes), &shapes, &steps)?
            }
            _ => return None,
        };
        code::find(folder, &kind, field, &change.before, &change.now)
    }

    /// All changes as data, for an agent that wants to know what a person has done.
    pub fn to_value<G: Game>(&self, session: &Session<G>) -> Value {
        let saved = self.saved.iter().map(|one| {
            let mut out = json!({"path": one.path, "before": one.before, "now": one.now, "state": "saved",
                "file": one.file, "line": one.line, "counts_for": one.reach});
            if one.like != Like::Itself {
                out["reads"] = [&one.before, &one.now].map(|value| one.like.told(value)).to_vec().into();
            }
            out
        });
        let open = self.changes.iter().map(|change| {
            let mut out = json!({"path": change.spot.to_string(), "before": change.before, "now": change.now});
            out["state"] = "not saved".into();
            if change.like != Like::Itself {
                out["reads"] = [&change.before, &change.now].map(|value| change.like.told(value)).to_vec().into();
            }
            match &change.source {
                Source::Code(why) => {
                    out["state"] = "in the code".into();
                    out["why"] = why.as_str().into();
                    if let Some(line) = self.code(session, change) {
                        out["file"] = line.file.into();
                        out["line"] = line.line.into();
                        out["text"] = line.text.into();
                        if !line.new.is_empty() {
                            out["new"] = line.new.into();
                        }
                    }
                }
                Source::Scene(homes) => {
                    let which = change.home.map_or(&homes[..], |i| &homes[i..=i]);
                    out["counts_for"] = which.iter().map(Home::to_string).collect::<Vec<_>>().into();
                    out["file"] = format!("{ASSETS}{}", which[0].file).into();
                }
                Source::File => {
                    if let Spot::File(file, _) = &change.spot {
                        out["file"] = file.as_str().into();
                    }
                }
            }
            if let Some(fault) = &change.fault {
                out["fault"] = fault.to_string().into();
            }
            out
        });
        json!({"game": G::NAME, "changes": saved.chain(open).collect::<Vec<_>>()})
    }

    /// `.x/tune/changes.json`, which also tells it when the game is gone.
    fn write_down<G: Game>(&mut self, session: &mut Session<G>) {
        if cfg!(feature = "packaged")
            || !session.keeps
            || (self.changes.is_empty() && self.saved.is_empty() && self.written.is_none())
        {
            return;
        }
        let text = format!("{:#}\n", self.to_value(session));
        if self.written.as_ref() == Some(&text) {
            return;
        }
        let place = session.root.join(CHANGES);
        let done = place.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| replace(&place, &text));
        if let Err(e) = done {
            session.once(&Fault::from(e).at(CHANGES, 0));
        }
        self.written = Some(text);
    }

    /// What was not saved when the game ended the last time: paths and values.
    pub fn left<G: Game>(&self, session: &Session<G>) -> Vec<(String, Value)> {
        if self.written.is_some() || !session.keeps {
            return Vec::new();
        }
        let text = std::fs::read_to_string(session.root.join(CHANGES)).unwrap_or_default();
        let all: Value = agentengine_reflect::serde_json::from_str(&text).unwrap_or_default();
        let open = all["changes"].as_array().into_iter().flatten().filter(|one| one["state"] == "not saved");
        open.filter_map(|one| Some((one["path"].as_str()?.to_owned(), one["now"].clone()))).collect()
    }
}

pub const CHANGES: &str = ".x/tune/changes.json";

impl Draft {
    fn read(&mut self) -> Result<()> {
        self.value = read_text(&self.text)?;
        if self.notes.is_empty() {
            self.notes = notes_of_text(&self.text).into_iter().collect();
        }
        Ok(())
    }
}

fn draft_now(applied: Option<Instant>) -> bool {
    applied.is_none_or(|at| at.elapsed() >= TEXTS)
}

fn gone(spot: &Spot) -> Fault {
    Fault::new(format!("there is no `{spot}` at the moment"))
}

fn changed(file: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(file).and_then(|data| data.modified()).ok()
}

/// Nobody ever sees half a file.
fn replace(file: &std::path::Path, text: &str) -> std::io::Result<()> {
    let mut name = file.as_os_str().to_owned();
    name.push(".new");
    std::fs::write(&name, text)?;
    std::fs::rename(&name, file).inspect_err(|_| drop(std::fs::remove_file(&name)))
}

/// The entity at the beginning of a path, the rest, and whether it stands for all of its prefab.
fn entity_of<G: Game>(session: &Session<G>, world: &World, path: &str) -> Option<(String, String, bool)> {
    let (first, rest) = path.split_once('/').unwrap_or((path, ""));
    if world.find(first).is_some() {
        return Some((first.into(), rest.into(), false));
    }
    // `hero.health.most`, where `hero.hand` can be an entity too.
    if rest.is_empty() {
        for (at, _) in first.rmatch_indices('.') {
            if world.find(&first[..at]).is_some() {
                return Some((first[..at].into(), first[at + 1..].replace('.', "/"), false));
            }
        }
    }
    let end = path.find(['.', '/']).unwrap_or(path.len());
    let (first, rest) = path.split_at(end);
    session.base().scenes.prefabs().find(|prefab| *prefab == first)?;
    let own = |origin: &Origin| {
        origin.prefab.as_deref() == Some(first)
            || origin.name.is_empty() && origin.file == format!("prefabs/{first}.toml")
    };
    let (entity, _) = world.all::<Origin>().find(|(_, origin)| own(origin))?;
    let root = world.label(entity);
    // `hero.hand/light/energy` is a part of it.
    let ends = rest.match_indices(['.', '/']).map(|(at, _)| at).chain([rest.len()]).collect::<Vec<_>>();
    let part = ends.into_iter().rev().find(|end| world.find(&format!("{root}{}", &rest[..*end])).is_some())?;
    let inside = rest[part..].trim_start_matches(['.', '/']).replace('.', "/");
    Some((format!("{root}{}", &rest[..part]), inside, true))
}

/// The types of the files that the engine reads.
fn shape_of(file: &str) -> Option<(Shape, Shapes)> {
    let mut shapes = Shapes::default();
    let folder = file.strip_prefix(ASSETS)?.split('/').next()?;
    let shape = match folder {
        crate::effects::FOLDER => agentengine_particles::Effect::describe(&mut shapes),
        crate::figures::FOLDER => agentengine_animation::Graph::describe(&mut shapes),
        crate::sound::MUSIC => crate::sound::Piece::describe(&mut shapes),
        crate::ground::FOLDER => agentengine_land::Decal::describe(&mut shapes),
        _ => agentengine_sprite::Sheet::describe(&mut shapes),
    };
    Some((shape, shapes))
}

/// The name of the entity that a handle stands for.
fn name_of(world: &World, value: &Value) -> Option<Value> {
    let entity = Entity::from_value(value, &mut Reader::strict())?;
    Some(world.name(entity)?.into())
}
fn name_entities(rows: &mut [Row], world: &World) {
    for row in rows {
        match &mut row.kind {
            rows::Kind::Group(inner) => name_entities(inner, world),
            rows::Kind::Entity => row.value = name_of(world, &row.value).unwrap_or(row.value.take()),
            _ => {}
        }
    }
}
/// All lines, without the groups around them.
fn flat(rows: Vec<Row>) -> Vec<Row> {
    let one = |row: Row| match row.kind {
        rows::Kind::Group(inner) => flat(inner),
        _ => vec![row],
    };
    rows.into_iter().flat_map(one).collect()
}

/// Give the lines of a file the comments and limits of the type behind it.
fn explain(rows: &mut [Row], shape: &Shape, shapes: &Shapes) {
    for row in rows {
        if let rows::Kind::Group(inner) = &mut row.kind {
            explain(inner, shape, shapes);
        }
        let steps: Vec<&str> = row.path.split('/').collect();
        let Some(field) = field_of(shape, shapes, &steps) else { continue };
        if row.doc.is_empty() {
            row.doc = field.doc.trim().into();
        }
        if let rows::Kind::Number(limits) = &mut row.kind {
            (limits.min, limits.max) = (field.min, field.max);
            limits.whole = matches!(&field.shape, Shape::Whole(_));
        }
    }
}

/// The field at the end of a path. `None` where the type is written in a form of its own.
fn field_of<'a>(shape: &'a Shape, shapes: &'a Shapes, steps: &[&str]) -> Option<&'a agentengine_reflect::FieldShape> {
    let (first, rest) = steps.split_first()?;
    match shape {
        Shape::Optional(inner) => field_of(inner, shapes, steps),
        Shape::List(inner) | Shape::Array(inner, _) | Shape::Map(inner) => field_of(inner, shapes, rest),
        Shape::Named(name) => {
            let fields: Vec<_> = match &shapes.get(name)?.kind {
                TypeKind::Struct { fields, .. } => fields.iter().collect(),
                TypeKind::Enum { variants } => variants.iter().flat_map(|one| &one.fields).collect(),
            };
            let field = fields.into_iter().find(|field| same_name(field.name, first))?;
            if rest.is_empty() { Some(field) } else { field_of(&field.shape, shapes, rest) }
        }
        _ => None,
    }
}

/// The name of the type that has the last field of a path.
fn kind_of(shape: Shape, shapes: &Shapes, steps: &[&str]) -> Option<String> {
    let mut name = match &shape {
        Shape::Named(name) => name.clone(),
        Shape::Optional(inner) | Shape::List(inner) | Shape::Array(inner, _) | Shape::Map(inner) => {
            let rest = if matches!(shape, Shape::Optional(_)) { steps } else { steps.get(1..)? };
            return kind_of((**inner).clone(), shapes, rest);
        }
        _ => return None,
    };
    if let Some((first, rest)) = steps.split_first().filter(|(_, rest)| !rest.is_empty()) {
        let field = match &shapes.get(&name)?.kind {
            TypeKind::Struct { fields, .. } => fields.iter().find(|field| field.name == *first).map(|f| (f, rest)),
            TypeKind::Enum { variants } => {
                let variant = variants.iter().find(|one| one.name == *first)?;
                let next = variant.fields.iter().find(|field| rest.first() == Some(&field.name));
                next.map(|field| (field, &rest[1..]))
            }
        };
        if let Some((field, rest)) = field.filter(|(_, rest)| !rest.is_empty()) {
            name = kind_of(field.shape.clone(), shapes, rest).unwrap_or(name);
        }
    }
    Some(name)
}

/// Read a changed text before the game does.
fn check<G: Game>(session: &Session<G>, file: &str, table: Option<&'static dyn Reload>, text: &str) -> Result<()> {
    let faults = match file.strip_prefix(ASSETS).and_then(|file| file.split_once('/')) {
        _ if table.is_some() => return table.map_or(Ok(()), |table| table.reload(text)),
        Some((crate::effects::FOLDER, _)) => agentengine_particles::read(file, text).err(),
        Some((crate::ground::FOLDER, _)) => crate::library::read::<agentengine_land::Decal>(file, text).err(),
        Some((crate::sound::MUSIC, _)) => crate::sound::read(file, text, &session.base().library).err(),
        _ => None,
    };
    faults.and_then(|mut faults| (!faults.is_empty()).then(|| faults.swap_remove(0))).map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests;
