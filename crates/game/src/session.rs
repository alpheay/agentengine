//! A game that runs: its state, the keys, and what is remembered of it. No window, no picture, no clock.
use crate::base::{Base, shown};
use crate::controls::Controls;
use crate::crash::{UNFINISHED, guard};
use crate::effects::Trail;
use crate::figures;
use crate::files::Files;
use crate::frame::Marks;
use crate::game::{Ask, Game, Ran, Settings, Sound, Start, Step, Told};
use crate::hints;
use crate::places::Places;
use crate::recording::{self, Begun, same_scenes, unwrap, wrap};
use crate::sound::{self, Now};
use crate::view::View;
use agentengine_animation::{Animator, Poses};
use agentengine_core::{Fault, Result, Tick};
use agentengine_reflect::{Reader, Reflect, Shape, Shapes, TypeKind, Value, closest, json, state_hash};
use agentengine_sim::{Player, Recorder, Replay, Simulation};
use agentengine_sprite::{self as sprite, Camera2, Past, SpriteAnimation};
use agentengine_world::{Random, Types, World};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How many ticks lie between two hashes of a recording.
pub(crate) const EVERY: u32 = 60;
const LOG: usize = 10_000;
const TIMES: usize = 600;

/// The state of a game as [`agentengine_sim`] sees it, so that recordings can be played and checked:
/// `agentengine_sim::check::<State<Pong>>(&replay)`.
pub struct State<G: Game> {
    pub game: G,
    pub(crate) told: Told,
    /// What any tick so far has called. A game that waits behind a menu has not forgotten its physics. It is not saved.
    ran: Ran,
    pub(crate) base: Base,
}

pub(crate) fn reader(types: &Arc<Types>) -> Reader {
    Reader::tolerant().give(types.clone())
}

impl<G: Game> State<G> {
    pub(crate) fn new(game: G, base: Base) -> Self {
        Self { game, told: Told::default(), ran: Ran::default(), base }
    }
}

impl<G: Game> Simulation for State<G> {
    type Command = G::Command;

    fn restore(_seed: u64, state: &[u8]) -> Result<Self> {
        let base = Base::known::<G>()?;
        let kept = unwrap(state).ok_or_else(|| Fault::new("the recording is of another version of the engine"))?;
        agentengine_reflect::load_with(kept.state, reader(&base.types)).map(|(game, _)| Self::new(game, base))
    }
    fn save(&self) -> Vec<u8> {
        wrap(self.base.scenes.hash(), &agentengine_reflect::save(&self.game))
    }
    fn step(&mut self, tick: Tick, commands: &[G::Command]) {
        self.told = Told::default();
        let library = &self.base.library;
        let sprite_events = match self.game.world_mut() {
            Some(world) if world.first::<SpriteAnimation>().is_some() => {
                sprite::animate(world, &library.art(), Tick::DT)
            }
            _ => Vec::new(),
        };
        self.game.step(&mut Step {
            commands,
            tick,
            seconds: Tick::DT,
            time: tick.seconds(),
            sprite_events: &sprite_events,
            told: &mut self.told,
            base: &self.base,
        });
        self.ran.add(self.told.ran);
        hints::look(&mut self.game, self.ran, tick.0, library, &mut self.told.warnings);
        let Some(world) = self.game.world_mut() else { return };
        if !self.told.animated && figures::moves(world) {
            figures::animate(world, library);
        }
        if world.first::<Camera2>().is_some() {
            sprite::follow(world, Tick::DT);
        }
        sound::figures(world, &sprite_events, tick.0, &mut self.told.sounds);
        agentengine_particles::sweep(world, tick.0);
    }
    fn state_hash(&self) -> u64 {
        state_hash(&self.game)
    }
    fn write_command(command: &G::Command, out: &mut Vec<u8>) {
        out.extend(command.to_save().to_string().into_bytes());
    }
    fn read_command(bytes: &[u8]) -> Result<G::Command> {
        let value = agentengine_reflect::serde_json::from_slice(bytes)
            .map_err(|e| Fault::new(format!("a command of the recording is damaged: {e}")))?;
        let mut reader = Reader::tolerant();
        let command = G::Command::from_value(&value, &mut reader);
        reader.finish()?;
        command.ok_or_else(|| Fault::new(format!("this game has no command {value}")))
    }
}

/// Where saved games go.
pub(crate) enum Saves {
    Folder(PathBuf),
    /// For tests, which must not see each other's.
    Memory(BTreeMap<String, Vec<u8>>),
}

impl Saves {
    fn write(&mut self, name: &str, bytes: Vec<u8>) -> Result<()> {
        match self {
            Self::Memory(all) => drop(all.insert(name.into(), bytes)),
            Self::Folder(folder) => {
                let file = folder.join(format!("{}.json", plain(name)));
                std::fs::create_dir_all(&*folder)?;
                // A crash while writing leaves the old one.
                let new = file.with_extension("tmp");
                std::fs::write(&new, bytes).and_then(|()| std::fs::rename(&new, &file)).map_err(|e| {
                    Fault::from(e).at(file.display().to_string(), 0).fix("check the disk and its permissions")
                })?;
            }
        }
        Ok(())
    }
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        match self {
            Self::Memory(all) => all.get(name).cloned(),
            Self::Folder(folder) => std::fs::read(folder.join(format!("{}.json", plain(name)))).ok(),
        }
    }
}

/// A name of a save cannot leave its folder.
fn plain(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || "-_ ".contains(c) { c } else { '_' }).collect()
}

/// What the graphics card needs beside a composed picture.
#[derive(Clone, Copy)]
pub(crate) struct Live<'a> {
    pub world: Option<&'a World>,
    pub past: &'a Past,
    pub trail: &'a Trail,
}

/// Commands of a recording that is played.
struct Script {
    replay: Replay,
    next: usize,
    /// Whether another state than the recorded one was told.
    differs: bool,
}

pub(crate) struct Session<G: Game> {
    pub state: State<G>,
    pub tick: Tick,
    pub seed: u64,
    pub settings: Settings,
    pub controls: Controls,
    /// Where `.x` goes.
    pub root: PathBuf,
    pub files: Files,
    /// The transforms of the tick before, when somebody draws between two ticks.
    pub places: Places,
    /// The same for the drawing of sprites and of figures.
    pub past: Past,
    pub poses: Poses,
    pub smooth: bool,
    /// Where the particles come from.
    pub trail: Trail,
    pub previous: Option<G>,
    /// The view of the tick before.
    pub view: Option<View>,
    pub sounds: Vec<Sound>,
    pub music: Option<Option<String>>,
    /// What can be heard at the moment.
    pub now: Now,
    pub marks: Marks,
    pub quit: bool,
    /// Why the game cannot go on.
    pub broken: Option<Fault>,
    pub saves: Saves,
    /// Panics leave the step, for a test.
    pub loud: bool,
    /// Tell faults on the error output too.
    pub talks: bool,
    queue: Vec<G::Command>,
    /// Runs all the time, so that a panic leaves a recording. `None` until the next tick starts one.
    black_box: Option<Recorder>,
    pub keeps: bool,
    recording: Option<(Recorder, Begun)>,
    /// How the present state has begun, while nobody has changed it.
    begun: Begun,
    script: Option<Script>,
    /// A recording has come to its end. Whoever shows it stops there.
    pub played: bool,
    log: VecDeque<(Tick, Value)>,
    times: VecDeque<Duration>,
}

impl<G: Game> Session<G> {
    /// `folder` has the files of the game.
    pub fn new(seed: u64, scene: Option<&str>, folder: PathBuf) -> Result<Self> {
        let settings = Settings::of::<G>();
        let mut controls = Controls::new(settings.bindings.clone())
            .map_err(|f| Fault { cause: format!("{} in the settings of the game", f.cause), ..f })?;
        controls.resize(settings.size, settings.canvas.into());
        let mut files = Files::new(&folder, &settings.tables);
        // A file can be newer than the program.
        let mut faults = files.read(true);
        let base = Base::open::<G>(&folder)?;
        faults.extend(base.check());
        let first = first::<G>(seed, scene, &base).map_err(|fault| {
            // It names only one of the mistakes, or several in one text. Here is each by itself.
            let known = |line: &str| faults.iter().any(|other| line.contains(&other.cause));
            let at = faults.iter().rposition(|other| fault.cause.contains(&other.cause));
            let last = at.filter(|_| fault.cause.lines().all(known)).map(|at| faults.remove(at));
            faults.iter().filter(|other| **other != fault).for_each(|other| eprintln!("{other}"));
            last.unwrap_or(fault)
        })?;
        let mut session = Self::with(State::new(first, base), settings, controls, files, folder);
        session.seed = seed;
        session.read_bindings();
        session.files.take_changed_bindings();
        session.trail.begin(session.state.game.world(), session.tick);
        faults.iter().for_each(|fault| session.fault(fault));
        session.advise();
        session.begun = Begun::Anew(scene.map(str::to_owned));
        Ok(session)
    }
    /// A state that is only looked at. It knows the files of the game and watches none of them.
    pub fn around(game: G, base: Base, settings: Settings) -> Result<Self> {
        let (controls, folder) = (Controls::new(settings.bindings.clone())?, base.folder.join(".x/alone"));
        let files = Files::new(&folder, &[]);
        let mut session = Self::with(State::new(game, base), settings, controls, files, folder);
        session.keeps = false;
        session.trail.begin(session.state.game.world(), session.tick);
        Ok(session)
    }
    fn with(state: State<G>, settings: Settings, controls: Controls, files: Files, folder: PathBuf) -> Self {
        Self {
            state,
            tick: Tick(0),
            seed: 0,
            controls,
            saves: Saves::Folder(folder.join(".x/saves")),
            root: folder,
            files,
            places: Places::default(),
            past: Past::default(),
            poses: Poses::new(),
            smooth: false,
            trail: Trail::default(),
            previous: None,
            view: None,
            sounds: Vec::new(),
            music: None,
            now: Now::default(),
            marks: Marks::default(),
            quit: false,
            broken: None,
            loud: false,
            talks: false,
            queue: Vec::new(),
            black_box: None,
            keeps: cfg!(not(feature = "packaged")),
            recording: None,
            begun: Begun::Later,
            script: None,
            played: false,
            log: VecDeque::new(),
            times: VecDeque::new(),
            settings,
        }
    }
    /// Tell faults on the error output from now on, and those that there were.
    pub fn talk(&mut self) {
        for (_, event) in &self.log {
            if let (Some("error" | "warn"), Some(text)) = (event["level"].as_str(), event["text"].as_str()) {
                eprintln!("{text}");
            }
        }
        self.talks = true;
    }
    /// Put recordings and saves into `.x` of another folder.
    pub fn write_to(&mut self, root: PathBuf) {
        self.saves = Saves::Folder(root.join(".x/saves"));
        self.root = root;
        self.read_bindings();
    }

    /// Mistakes that would only show as an empty picture.
    fn advise(&mut self) {
        match self.state.game.world() {
            None => {
                let mut shapes = Shapes::default();
                if let Shape::Named(name) = G::describe(&mut shapes)
                    && let Some(TypeKind::Struct { fields, .. }) = shapes.get(&name).map(|shape| &shape.kind)
                    && let Some(field) = fields.iter().find(|f| f.name == "world")
                    && matches!(field.shape, Shape::Map(_) | Shape::Any | Shape::Named(_))
                {
                    self.fault(&Fault::new("the state has a world, but nothing of it is drawn").fix(format!(
                        "add `fn world(&self) -> Option<&World> {{ Some(&self.{}) }}` to `impl Game`",
                        field.name
                    )));
                }
            }
            Some(world) if !self.state.base.types.names().all(|name| world.types().contains(name)) => {
                self.fault(
                    &Fault::new("the world does not know all components of the game by name")
                        .fix("make it with `start.world()` and not with `World::new()`"),
                );
            }
            Some(world) => {
                let from_files = !agentengine_scene::loaded(world).is_empty();
                if from_files && self.state.game.world_mut().is_none() {
                    self.fault(&Fault::new("the scene files cannot change the entities while the game runs").fix(
                        "add `fn world_mut(&mut self) -> Option<&mut World> { Some(&mut self.world) }` to `impl Game`",
                    ));
                }
            }
        }
    }

    pub fn base(&self) -> &Base {
        &self.state.base
    }
    pub fn world(&self) -> Option<&World> {
        self.state.game.world()
    }
    /// What a picture takes from the game itself.
    pub fn live(&self) -> Live<'_> {
        Live { world: self.world(), past: &self.past, trail: &self.trail }
    }

    /// A recording gives the commands, and nobody else.
    pub fn is_played(&self) -> bool {
        self.script.is_some()
    }

    pub fn send(&mut self, command: G::Command) {
        self.queue.push(command);
    }

    /// Compute one tick, if the game can go on.
    pub fn step(&mut self) {
        if self.broken.is_some() {
            return;
        }
        for fault in self.files.look() {
            self.fault(&fault);
        }
        if self.files.take_changed_bindings() {
            self.read_bindings();
        }
        if self.files.scenes_changed {
            self.take_scenes();
        }
        if self.keeps && self.black_box.is_none() {
            self.black_box = Some(Recorder::new(self.seed, self.tick, &self.state, EVERY));
        }
        self.look_at_files();
        if self.smooth {
            self.places.keep(self.state.game.world());
            if let Some(world) = self.state.game.world() {
                self.past.remember(world);
            }
            self.previous = self.state.game.previous();
            self.view = self.state.game.view();
        }
        let tick = self.tick.next();
        let mut commands = std::mem::take(&mut self.queue);
        let began = Instant::now();
        let result = if self.loud {
            self.compute(tick, &mut commands);
            Ok(())
        } else {
            guard(|| self.compute(tick, &mut commands))
        };
        if self.times.len() == TIMES {
            self.times.pop_front();
        }
        self.times.push_back(began.elapsed());
        if let Err(fault) = result {
            return self.stop(fault, tick, &commands);
        }
        self.tick = tick;
        self.trail.keep(self.state.game.world(), tick);
        self.pose();
        self.compare();
        let recording = self.recording.as_mut().map(|(recorder, _)| recorder);
        for recorder in self.black_box.as_mut().into_iter().chain(recording) {
            recorder.record(tick, &commands, &self.state);
        }
        self.controls.end_tick();
        self.listen();
        self.look_for_problems();
    }

    /// What the entities ask for and cannot have: missing images, clips, effects and bones, and bodies that the physics
    /// refuses. Without `all` only what is quick to find.
    pub fn problems(&self, all: bool) -> Vec<Fault> {
        let mut faults = Vec::new();
        let game = &self.state.game;
        let mut told = |item: &dyn Reflect| {
            for one in item.to_value().as_array().into_iter().flatten() {
                if let (Some(entity), Some(cause)) = (one["entity"].as_str(), one["cause"].as_str()) {
                    faults.push(Fault::new(format!("`{entity}`: {cause}")).fix(one["fix"].as_str().unwrap_or("")));
                }
            }
        };
        // Whatever part of the state has a list of this name and form.
        game.each_part(&mut |part| {
            if part.item.part_kind() == agentengine_reflect::Kind::Object {
                part.item.with_part("problems", &mut told);
            }
        });
        let Some(world) = game.world() else { return faults };
        for (entity, animator) in world.all::<Animator>().filter(|(_, animator)| !animator.problem.is_empty()) {
            faults.push(Fault::new(format!("the animator of `{}`: {}", world.label(entity), animator.problem)));
        }
        if all {
            let library = &self.state.base.library;
            faults.extend(crate::effects::problems(world, library));
            if crate::plane::has_plane(world) {
                faults.extend(crate::plane::problems(world, &library.art()));
            }
        }
        faults
    }
    /// Tell them now and then, each once. Nobody reads them in a build for players.
    fn look_for_problems(&mut self) {
        let all = self.tick.0 == 1 || self.tick.0.is_multiple_of(600);
        if cfg!(feature = "packaged") || !self.keeps || !(all || self.tick.0.is_multiple_of(30)) {
            return;
        }
        for fault in self.problems(all) {
            self.once(&fault);
        }
    }

    /// Models, sheets, effects and graphs that have changed. A recording needs the old ones: how long a clip lasts can
    /// decide what comes next.
    pub fn look_at_files(&mut self) {
        if self.recording.is_some() || self.script.is_some() {
            return;
        }
        let library = &self.state.base.library;
        if std::mem::take(&mut self.files.texts_changed) {
            library.refresh();
        }
        library.poll();
    }
    /// Keep how the figures stand, to draw them between two ticks.
    fn pose(&mut self) {
        if self.smooth
            && let Some(world) = self.state.game.world().filter(|world| world.first::<Animator>().is_some())
        {
            let library = &self.state.base.library;
            library.prepare(world);
            self.poses.update(world, &library.figures());
        }
    }

    /// Take over changed scene files, unless a recording needs the old ones.
    fn take_scenes(&mut self) {
        if self.script.is_some() {
            return;
        }
        if self.recording.is_some() {
            let text = "a scene file has changed; the game takes it over when the recording has ended";
            if !self.log.iter().any(|(_, event)| event["text"] == text) {
                self.note(text);
            }
            return;
        }
        if let Err(faults) = self.reload_scenes() {
            faults.iter().for_each(|fault| self.fault(fault));
        }
    }
    /// Bring what has changed in the scene files into the world. Returns what that was.
    pub fn reload_scenes(&mut self) -> Result<String, Vec<Fault>> {
        if self.recording.is_some() || self.script.is_some() {
            let fault = Fault::new("a recording needs the scene files as they were").fix("end it first");
            return Err(vec![fault]);
        }
        self.files.scenes_changed = false;
        let State { game, base, .. } = &mut self.state;
        let changes = base.reload::<G>(game.world_mut())?;
        if changes.is_empty() {
            return Ok(String::new());
        }
        self.edited();
        let text = agentengine_scene::summary(&changes).trim_end().to_owned();
        self.note(&format!("the scene files have changed the world:\n{text}"));
        Ok(text)
    }

    /// Whether a recording that is played leads where it did.
    fn compare(&mut self) {
        let Some(script) = &mut self.script else { return };
        let hashes = &script.replay.hashes;
        if !script.differs
            && let Ok(at) = hashes.binary_search_by_key(&self.tick, |(tick, _)| *tick)
            && hashes[at].1 != UNFINISHED
            && hashes[at].1 != self.state.state_hash()
        {
            script.differs = true;
            let agreed = at.checked_sub(1).map_or(0, |at| hashes[at].0.0);
            self.fault(
                &Fault::new(format!("the recording had another state here; they were the same at tick {agreed}"))
                    .fix("the game has changed since, or its step uses something that is not in its state"),
            );
        }
        if self.script.as_ref().is_some_and(|script| script.replay.until <= self.tick) {
            self.script = None;
            self.played = true;
            self.note("the recording ends here");
        }
    }

    fn compute(&mut self, tick: Tick, commands: &mut Vec<G::Command>) {
        match &mut self.script {
            Some(script) => {
                while let Some((at, bytes)) = script.replay.commands.get(script.next)
                    && *at <= tick
                {
                    commands.extend(State::<G>::read_command(bytes));
                    script.next += 1;
                }
            }
            None => self.state.game.controls(&self.controls, commands),
        }
        self.state.step(tick, commands);
    }

    /// Take what the tick has told.
    fn listen(&mut self) {
        let mut told = std::mem::take(&mut self.state.told);
        let world = self.state.game.world();
        let heard = self.now.hear(world, self.tick, &mut told.sounds, told.music.as_ref());
        let missing = self.now.problems(world, &told.sounds, &self.state.base.library);
        heard.into_iter().for_each(|event| self.remember(event));
        missing.iter().for_each(|fault| self.once(fault));
        for event in told.log {
            self.remember(event);
        }
        for fault in told.faults {
            self.once(&fault);
        }
        for warning in told.warnings {
            let event = json!({"level": "warn", "text": warning.to_string()});
            if !self.log.iter().any(|(_, known)| *known == event) {
                self.remember(event);
            }
        }
        // Nobody may listen for hours.
        if self.sounds.len() < 256 {
            self.sounds.extend(told.sounds);
        }
        self.music = told.music.or(self.music.take());
        self.marks = told.marks;
        self.places.cut(&told.cuts);
        told.cuts.iter().for_each(|entity| self.past.forget(*entity));
        let asks = std::mem::take(self.controls.asks.get_mut());
        for name in asks.unknown {
            self.once(&self.controls.unknown(&name));
        }
        if !asks.rebind.is_empty() {
            self.rebind(asks.rebind);
        }
        for ask in told.asks {
            let done = match ask {
                Ask::Quit => {
                    self.quit = true;
                    Ok(())
                }
                Ask::Save(name) => {
                    let bytes = self.save();
                    self.saves.write(&name, bytes)
                }
                Ask::Load(name) => match self.saves.read(&name) {
                    Some(bytes) => self.load(&bytes),
                    None => {
                        self.note(&format!("there is no saved game `{name}`"));
                        Ok(())
                    }
                },
            };
            if let Err(fault) = done {
                self.fault(&fault);
            }
        }
    }

    pub fn remember(&mut self, event: Value) {
        if self.log.len() == LOG {
            self.log.pop_front();
        }
        self.log.push_back((self.tick, event));
    }
    pub fn note(&mut self, text: &str) {
        self.remember(json!({"level": "info", "text": text}));
    }
    /// A problem that does not stop the game.
    pub fn fault(&mut self, fault: &Fault) {
        if self.talks {
            eprintln!("{fault}");
        }
        self.remember(event_of(fault));
    }
    /// The same, unless it was told before.
    pub fn once(&mut self, fault: &Fault) {
        let event = event_of(fault);
        if !self.log.iter().any(|(_, known)| *known == event) {
            self.fault(fault);
        }
    }

    pub fn log(&self, since: Tick) -> Vec<(Tick, Value)> {
        self.log.iter().filter(|(tick, _)| *tick >= since).cloned().collect()
    }
    pub fn times(&self) -> Vec<Duration> {
        self.times.iter().copied().collect()
    }

    /// The state changed without a command, so what was recorded does not lead to it.
    pub fn edited(&mut self) {
        self.black_box = None;
        self.begun = Begun::Later;
        self.broken = None;
        (self.previous, self.view) = (None, None);
        self.places.forget();
        self.past = Past::default();
        self.poses = Poses::new();
        self.marks = Marks::default();
        self.trail.keep(self.state.game.world(), self.tick);
    }

    pub fn hash(&self) -> u64 {
        self.state.state_hash()
    }

    /// The state with its tick. [`load`](Self::load) and `--state` take it.
    pub fn save(&self) -> Vec<u8> {
        let scenes = format!("{:016x}", self.base().scenes.hash());
        let mut text = json!({"game": G::NAME, "tick": self.tick.0, "seed": self.seed, "scenes": scenes}).to_string();
        // Not through a value: a world can be large.
        text.pop();
        text.push_str(",\"state\":");
        text.push_str(&self.state.game.to_save().to_string());
        text.push('}');
        text.into_bytes()
    }

    pub fn load(&mut self, bytes: &[u8]) -> Result<()> {
        if self.recording.is_some() {
            return Err(Fault::new("a recording is running, and it cannot jump to another state").fix("stop it first"));
        }
        let mut saved: Value = agentengine_reflect::serde_json::from_slice(bytes).map_err(|e| {
            Fault::new(format!("this is no saved state: {e}")).fix("use a file that `save` has written")
        })?;
        let game = saved["game"].as_str().unwrap_or_default();
        if game != G::NAME {
            return Err(Fault::new(format!("the state belongs to the game `{game}`, not to `{}`", G::NAME))
                .fix("use a file that `save` has written"));
        }
        let mut reader = reader(&self.state.base.types);
        let state = G::from_value(&saved["state"].take(), &mut reader);
        let notes = reader.notes().to_vec();
        reader.finish()?;
        let state = state.ok_or_else(|| Fault::new("the saved state does not fit this game"))?;
        self.state.game = state;
        self.tick = Tick(saved["tick"].as_u64().unwrap_or(0));
        self.seed = saved["seed"].as_u64().unwrap_or(self.seed);
        self.edited();
        self.trail.begin(self.state.game.world(), self.tick);
        self.now.jump(self.state.game.world());
        notes.iter().for_each(|note| self.note(note));
        let scenes = saved["scenes"].as_str().and_then(|hash| u64::from_str_radix(hash, 16).ok());
        if scenes.is_some_and(|hash| hash != self.base().scenes.hash()) {
            let cause = "warning: the scene files have changed since this state was saved, and it goes on without that";
            self.fault(&Fault::new(cause).fix("`scene NAME` or `run` begins anew with them"));
        }
        Ok(())
    }

    /// Start again in one of the scenes, or at the beginning.
    pub fn restart(&mut self, scene: Option<&str>) -> Result<()> {
        if self.recording.is_some() {
            return Err(Fault::new("a recording is running, and it cannot jump to another state").fix("stop it first"));
        }
        for fault in self.files.read(false) {
            self.fault(&fault);
        }
        let base = self.state.base.again::<G>()?;
        for fault in base.check() {
            self.once(&fault);
        }
        let game = guard(|| first::<G>(self.seed, scene, &base))??;
        self.files.scenes_changed = false;
        self.state = State::new(game, base);
        self.tick = Tick(0);
        self.edited();
        self.begun = Begun::Anew(scene.map(str::to_owned));
        self.trail.begin(self.state.game.world(), self.tick);
        // Everything begins anew, the music too.
        self.now = Now::default();
        self.music = Some(None);
        Ok(())
    }

    pub fn record(&mut self) -> Result<()> {
        if self.broken.is_some() {
            return Err(Fault::new("the game has stopped").fix("load a state or a scenario first"));
        }
        let begun = if self.tick == Tick(0) { self.begun.clone() } else { Begun::Later };
        self.recording = Some((Recorder::new(self.seed, self.tick, &self.state, EVERY), begun));
        Ok(())
    }
    pub fn finish(&mut self) -> Result<Replay> {
        let (recorder, begun) = self.recording.take().ok_or_else(|| Fault::new("no recording is running"))?;
        Ok(recording::complete(recorder.finish(&self.state), &begun, &self.state.game))
    }
    /// Everything since the start or the last edit.
    pub fn recorded(&mut self) -> Option<Replay> {
        self.black_box.take().map(|recorder| recorder.finish(&self.state))
    }

    /// Play the commands of a recording instead of listening to the keys.
    pub fn play(&mut self, replay: Replay) -> Result<()> {
        replay.verify()?;
        if !same_scenes(&replay, self.base()) {
            self.note("the scene files have changed since the recording");
        }
        self.state = State::restore_replay(replay.seed, &replay.start)?;
        (self.seed, self.tick) = (replay.seed, replay.from);
        self.edited();
        self.trail.begin(self.state.game.world(), self.tick);
        self.script = Some(Script { replay, next: 0, differs: false });
        Ok(())
    }
    /// The step of `tick` did not come back. Leave everything that helps to find out why.
    fn stop(&mut self, fault: Fault, tick: Tick, commands: &[G::Command]) {
        let recording = self.recording.take().map(|(recorder, _)| recorder);
        let replay = self.black_box.take().or(recording).map(|recorder| {
            let mut replay = recorder.finish(&self.state);
            // The last hash is that of the half changed state, under the number of the last good tick.
            let from = replay.from;
            replay.hashes.retain(|(at, _)| at.next() < tick || *at == from);
            replay.until = tick;
            replay.hashes.push((tick, UNFINISHED));
            for command in commands {
                let mut bytes = Vec::new();
                State::<G>::write_command(command, &mut bytes);
                replay.commands.push((tick, bytes));
            }
            replay
        });
        let files = replay.map(|replay| self.leave(&replay, tick, &fault));
        let fix = match files {
            Some(Ok((replay, Some(state)))) => format!(
                "`--state {state}` starts right before it, and `--replay {replay}` leads there from the start and \
                 checks the repair"
            ),
            Some(Ok((replay, None))) => format!("`--replay {replay}` leads there and checks the repair"),
            Some(Err(e)) => format!("the recording could not be written: {e}"),
            None => String::new(),
        };
        let fault = Fault { cause: format!("{} (in tick {})", fault.cause, tick.0), ..fault }.fix(fix);
        self.fault(&fault);
        self.broken = Some(fault);
    }

    /// Write the recording and the state before its last tick.
    fn leave(&self, replay: &Replay, tick: Tick, fault: &Fault) -> Result<(String, Option<String>)> {
        let folder = self.root.join(".x/crash");
        std::fs::create_dir_all(&folder)?;
        let name = format!("{}-{}-tick{}", G::NAME, std::process::id(), tick.0);
        let file = folder.join(format!("{name}.replay"));
        std::fs::write(&file, replay.to_bytes())?;
        std::fs::write(folder.join(format!("{name}.txt")), format!("{fault}\n"))?;
        // The state in memory is half changed. Play up to the last good one, unless that takes too long.
        let began = Instant::now();
        let before = guard(|| {
            let mut player = Player::<State<G>>::new(replay).ok()?;
            while player.tick().next() < tick {
                player.step().ok()?;
                if began.elapsed() > Duration::from_secs(2) {
                    return None;
                }
            }
            Some(json!({"game": G::NAME, "tick": player.tick().0, "seed": self.seed,
                "state": player.sim().game.to_save()}))
        });
        let state = before.ok().flatten().and_then(|state| {
            let file = folder.join(format!("{name}.state.json"));
            std::fs::write(&file, state.to_string()).ok()?;
            Some(file.display().to_string())
        });
        Ok((file.display().to_string(), state))
    }

    /// Those of the code, then `input.toml` of the game, then that of the player.
    pub fn read_bindings(&mut self) {
        let mut bindings = self.settings.bindings.clone();
        let mut files = vec![self.root.join("input.toml")];
        if let Saves::Folder(folder) = &self.saves {
            files.push(folder.join("input.toml"));
        }
        for file in files {
            if let Ok(text) = std::fs::read_to_string(&file)
                && let Err(fault) = bindings.read(&file.display().to_string(), &text)
            {
                self.fault(&fault);
            }
        }
        if let Err(fault) = self.controls.set_bindings(bindings) {
            self.fault(&fault);
        }
    }

    fn rebind(&mut self, changes: Vec<(String, Vec<String>)>) {
        let done = self.controls.rebound(changes).and_then(|bindings| {
            if let Saves::Folder(folder) = &self.saves {
                std::fs::create_dir_all(folder)?;
                std::fs::write(folder.join("input.toml"), bindings.to_toml())?;
            }
            self.controls.set_bindings(bindings)
        });
        if let Err(fault) = done {
            self.fault(&fault);
        }
    }

    /// The same game at the same moment, to look into its future without changing it.
    pub fn copy(&self) -> Result<Self> {
        let base = self.base().clone();
        let bytes = agentengine_reflect::save(&self.state.game);
        let (game, _) = agentengine_reflect::load_with(&bytes, reader(&base.types))?;
        let mut state = Self::from_state(State::new(game, base), self);
        state.queue.clone_from(&self.queue);
        Ok(state)
    }
    fn from_state(state: State<G>, other: &Self) -> Self {
        Self {
            state,
            tick: other.tick,
            seed: other.seed,
            controls: other.controls.clone(),
            root: other.root.clone(),
            files: Files::none(),
            places: Places::default(),
            past: Past::default(),
            poses: Poses::new(),
            smooth: false,
            trail: other.trail.branch(),
            previous: None,
            view: None,
            sounds: Vec::new(),
            music: None,
            now: Now::default(),
            marks: other.marks.clone(),
            quit: false,
            broken: other.broken.clone(),
            saves: Saves::Memory(BTreeMap::new()),
            loud: false,
            talks: false,
            queue: Vec::new(),
            black_box: None,
            keeps: false,
            recording: None,
            begun: Begun::Later,
            script: other.script.as_ref().map(|s| Script { replay: s.replay.clone(), next: s.next, differs: true }),
            played: false,
            log: VecDeque::new(),
            times: VecDeque::new(),
            settings: Settings::of::<G>(),
        }
    }
}

fn event_of(fault: &Fault) -> Value {
    let level = if agentengine_scene::is_warning(fault) { "warn" } else { "error" };
    json!({"level": level, "text": fault.to_string()})
}

/// The first state of a game.
pub(crate) fn first<G: Game>(seed: u64, scene: Option<&str>, base: &Base) -> Result<G> {
    if let Some(scene) = scene {
        let known = base.names::<G>();
        if !known.iter().any(|name| name == scene) {
            let fix = if known.is_empty() {
                "this game has no scenes: write `assets/scenes/<name>.toml`, or name them in `Game::scenes`".into()
            } else {
                closest(scene, known.iter().map(String::as_str))
            };
            return Err(Fault::new(format!("there is no scene `{scene}`")).fix(fix));
        }
    }
    let scene = scene.map(str::to_owned);
    let mut start = Start { seed, scene, random: Random::new(seed), base: base.clone() };
    let game = G::new(&mut start).map_err(shown)?;
    // The file was asked for, and the game has shown something else.
    if let Some(scene) = &start.scene
        && base.has_scene(scene)
        && !G::scenes().contains(scene)
        && !game.world().is_some_and(|world| agentengine_scene::loaded(world).iter().any(|(name, _)| name == scene))
    {
        return Err(Fault::new(format!("the game did not load the scene file `{scene}`")).fix(
            "make the world in `Game::new` with `start.load(\"the usual scene\")`, which loads the one asked for",
        ));
    }
    Ok(game)
}
