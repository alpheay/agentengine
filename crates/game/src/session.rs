//! A game that runs: its state, the keys, and what is remembered of it. No window, no picture, no clock.
use crate::base::{Base, shown};
#[cfg(not(feature = "packaged"))]
use crate::controls::Heard;
use crate::controls::{Bindings, Controls};
use crate::crash::{UNFINISHED, guard};
use crate::effects::Trail;
use crate::figures;
use crate::files::Files;
use crate::frame::Marks;
use crate::freeze;
use crate::game::{Ask, Game, Ran, Settings, Start, Step, Told};
use crate::grip::{Gamepad, Grip};
use crate::hints;
use crate::look::Flash;
use crate::pages::Lent;
use crate::places::Places;
use crate::plane;
#[cfg(not(feature = "packaged"))]
use crate::player::Profile;
use crate::player::{Kept, Player, Preferences};
use crate::recording::{self, Begun, Course, same_scenes, unwrap, wrap};
use crate::rig;
use crate::rumble::{Rumble, RumbleCurve};
use crate::saves::{self, Make, Saved, Saves, shared};
use crate::sound::{self, Around, Asked, Cue, Ear, Now};
#[cfg(not(feature = "packaged"))]
use crate::trace::Heeded;
use crate::trail;
use crate::view::{Eye, View};
use agentengine_animation::{Animator, Poses};
use agentengine_core::{Fault, Result, Tick, Vec2, Vec3};
use agentengine_reflect::{Reader, Reflect, Shape, Shapes, TypeKind, Value, closest, json, state_hash};
use agentengine_sim::{Recorder, Replay, Simulation};
use agentengine_sprite::{self as sprite, Camera2, Past, SpriteAnimation, View2};
use agentengine_world::{Entity, Types, World};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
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
    /// What the game keeps for the player. It is not in the hash, but a step can depend on it, so it goes along.
    pub(crate) kept: Kept,
    /// Somebody wants to know what is refused.
    heeds: bool,
}

pub(crate) fn reader(types: &Arc<Types>) -> Reader {
    Reader::tolerant().give(types.clone())
}

impl<G: Game> State<G> {
    pub(crate) fn new(game: G, base: Base, kept: Kept) -> Self {
        Self { game, told: Told::default(), ran: Ran::default(), base, kept, heeds: false }
    }
}

impl<G: Game> Simulation for State<G> {
    type Command = G::Command;

    fn restore(_seed: u64, state: &[u8]) -> Result<Self> {
        let base = Base::known::<G>()?;
        let opened = unwrap(state).ok_or_else(|| Fault::new("the recording is of another version of the engine"))?;
        let (game, _) = agentengine_reflect::load_with(opened.state, reader(&base.types))?;
        Ok(Self::new(game, base, opened.kept))
    }
    fn save(&self) -> Vec<u8> {
        wrap(self.base.scenes.hash(), &self.kept, &agentengine_reflect::save(&self.game))
    }
    fn step(&mut self, tick: Tick, commands: &[G::Command]) {
        self.told = Told { refused: self.heeds.then(Vec::new), ..Told::default() };
        let library = &self.base.library;
        let sprite_events = match self.game.world_mut() {
            Some(world) if world.first::<SpriteAnimation>().is_some() && freeze::left(world) == 0 => {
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
            kept: &mut self.kept,
        });
        self.ran.add(self.told.ran);
        hints::look(&mut self.game, self.ran, tick.0, library, &mut self.told.warnings);
        let Some(world) = self.game.world_mut() else { return };
        let still = !self.told.animated && freeze::left(world) > 0;
        if !still && !self.told.animated && figures::moves(world) {
            figures::animate(world, library);
        }
        freeze::pass(world, still);
        Flash::pass(world);
        if self.told.cut_all {
            self.told.cuts = world.entities().collect();
        }
        if world.first::<Camera2>().is_some() {
            let jumped = sprite::follow_cuts(world, Tick::DT, &self.told.cuts);
            self.told.cuts.extend(jumped);
        }
        rig::follow(&mut self.game, library, &self.told.cuts);
        let Some(world) = self.game.world_mut() else { return };
        trail::pass(world, &self.told.cuts, still);
        sound::figures(world, &sprite_events, tick.0, library, &mut self.told.sounds);
        agentengine_particles::sweep(world, tick.0);
        agentengine_land::sweep(world, tick.0);
        crate::ground::settle(world, &self.base);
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

/// A state to which a session can come back, as often as it likes and on any thread. Much faster than a saved one. See
/// [`Play::copy`](crate::Play::copy).
#[cfg(not(feature = "packaged"))]
pub struct Moment<G: Game> {
    pub(crate) game: G,
    kept: Kept,
    ran: Ran,
    pub(crate) tick: Tick,
    pub(crate) seed: u64,
    /// In a lock, because what the game asks of them is written down in a cell.
    controls: std::sync::Mutex<Controls>,
    aimed: Option<Eye>,
    saves: Saves,
    /// A page of settings can change it, and then the interface is another one.
    profile: Profile,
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
    /// Where the camera was when no picture had shown it.
    pub(crate) aimed: Option<Eye>,
    pub poses: Poses,
    pub smooth: bool,
    /// Where the particles come from.
    pub trail: Trail,
    pub previous: Option<G>,
    /// The view of the tick before.
    pub view: Option<View>,
    pub sounds: Vec<Cue>,
    /// Short sounds on the beat of the music.
    pub stingers: Vec<String>,
    /// New shakes of the gamepad.
    pub rumbles: Vec<Rumble>,
    /// The one that the player used last, for the pictures of its buttons.
    pub gamepad: Gamepad,
    /// What can be heard at the moment.
    pub now: Now,
    pub marks: Marks,
    /// What the last tick has put somewhere else with [`Step::cut`](crate::Step::cut).
    pub cuts: Vec<Entity>,
    /// How often the state was changed by somebody else than its steps.
    pub edits: u32,
    /// The tick after which the last of them came.
    pub edited_at: Option<Tick>,
    pub quit: bool,
    /// Why the game cannot go on.
    pub broken: Option<Fault>,
    /// A page asks for them while it is described.
    pub saves: Rc<RefCell<Saves>>,
    /// Saved games that want a picture of this moment.
    pub unseen: Vec<String>,
    /// The settings of whoever plays, and what the game keeps for them.
    pub player: Player,
    /// A recording or a loaded state has brought along what was kept. The file of the player stays as it is until the
    /// game begins anew.
    borrowed: bool,
    /// The keys as the game has them, without those that the player has changed.
    usual: Arc<Bindings>,
    /// Panics leave the step, for a test.
    pub loud: bool,
    /// Tell faults on the error output too.
    pub talks: bool,
    queue: Vec<G::Command>,
    /// How often each command came, by its name, for somebody who wants to know.
    pub counted: Option<BTreeMap<String, u32>>,
    /// What the last tick has asked for, got and told, for somebody who asks why, see [`heed`](Self::heed).
    #[cfg(not(feature = "packaged"))]
    pub heeded: Option<Box<Heeded>>,
    /// Runs all the time, so that a panic leaves a recording. `None` until the next tick starts one.
    black_box: Option<Recorder>,
    pub keeps: bool,
    recording: Option<(Recorder, Begun, Course)>,
    /// How the present state has begun, while nobody has changed it.
    begun: Begun,
    /// The scene that was asked for last, and what was loaded then.
    asked: (Option<String>, Vec<String>),
    script: Option<Script>,
    /// A recording has come to its end. Whoever shows it stops there.
    pub played: bool,
    log: VecDeque<(Tick, Value)>,
    times: VecDeque<Duration>,
}

impl<G: Game> Session<G> {
    /// `folder` has the files of the game. Nobody has played it before.
    pub fn new(seed: u64, scene: Option<&str>, folder: PathBuf) -> Result<Self> {
        Self::begin(seed, scene, folder, Player::default())
    }
    /// The same for a player who may be known.
    pub fn begin(seed: u64, scene: Option<&str>, folder: PathBuf, mut player: Player) -> Result<Self> {
        let mut settings = Settings::of::<G>();
        if crate::files::read_tables(&folder, &settings.tables) {
            // They can say which theme or keys there are, and a file can be newer than the program.
            settings = Settings::of::<G>();
        }
        let mut controls = Controls::new(settings.bindings.clone())
            .map_err(|f| Fault { cause: format!("{} in the settings of the game", f.cause), ..f })?;
        controls.resize(settings.size, settings.canvas.into());
        let mut files = Files::new(&folder, &settings.tables);
        // A file can be newer than the program.
        let mut faults = files.read(true);
        let base = Base::open::<G>(&folder)?;
        faults.extend(base.check());
        files.watch(base.types.folders().map(|folder| (folder, base.types.ending_of_files(folder))).collect());
        faults.append(&mut player.faults);
        let kept = player.kept();
        let (first, told) = first::<G>(seed, scene, &base, &kept).map_err(|fault| {
            // It names only one of the mistakes, or several in one text. Here is each by itself.
            let known = |line: &str| faults.iter().any(|other| line.contains(&other.cause));
            let at = faults.iter().rposition(|other| fault.cause.contains(&other.cause));
            let last = at.filter(|_| fault.cause.lines().all(known)).map(|at| faults.remove(at));
            faults.iter().filter(|other| **other != fault).for_each(|other| eprintln!("{other}"));
            last.unwrap_or(fault)
        })?;
        faults.extend(told);
        let mut session = Self::with(State::new(first, base, kept), settings, controls, files, folder);
        session.seed = seed;
        session.player = player;
        session.read_bindings();
        session.files.take_changed_bindings();
        session.trail.begin(session.state.game.world(), session.tick);
        faults.iter().for_each(|fault| session.fault(fault));
        session.advise();
        session.begun = Begun::Anew(scene.map(str::to_owned));
        session.asked = (scene.map(str::to_owned), session.loaded());
        Ok(session)
    }
    /// A state that is only looked at. It knows the files of the game and watches none of them.
    pub fn around(game: G, base: Base, settings: Settings) -> Result<Self> {
        let (controls, folder) = (Controls::new(settings.bindings.clone())?, base.folder.join(".x/alone"));
        let files = Files::new(&folder, &[]);
        let mut session = Self::with(State::new(game, base, Kept::default()), settings, controls, files, folder);
        session.keeps = false;
        session.trail.begin(session.state.game.world(), session.tick);
        Ok(session)
    }
    /// Its state is that of a new game in this scene, so a recording of it can begin anew.
    pub fn begins(&mut self, scene: Option<&str>) {
        self.begun = Begun::Anew(scene.map(str::to_owned));
    }
    fn with(state: State<G>, settings: Settings, controls: Controls, files: Files, folder: PathBuf) -> Self {
        Self {
            state,
            tick: Tick(0),
            seed: 0,
            usual: controls.share_bindings(),
            player: Player::default(),
            borrowed: false,
            controls,
            saves: shared(Saves::folder(folder.join(".x/saves"))),
            unseen: Vec::new(),
            root: folder,
            files,
            places: Places::default(),
            past: Past::default(),
            aimed: None,
            poses: Poses::new(),
            smooth: false,
            trail: Trail::default(),
            previous: None,
            view: None,
            sounds: Vec::new(),
            stingers: Vec::new(),
            rumbles: Vec::new(),
            gamepad: Gamepad::default(),
            now: Now::default(),
            marks: Marks::default(),
            cuts: Vec::new(),
            edits: 0,
            edited_at: None,
            quit: false,
            broken: None,
            loud: false,
            talks: false,
            queue: Vec::new(),
            counted: None,
            #[cfg(not(feature = "packaged"))]
            heeded: None,
            black_box: None,
            keeps: cfg!(not(feature = "packaged")),
            recording: None,
            begun: Begun::Later,
            asked: (None, Vec::new()),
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
        self.saves = shared(Saves::folder(root.join(".x/saves")));
        self.root = root;
    }
    /// How loud and so on it is now: what the game and the player say.
    pub fn preferences(&self) -> Preferences {
        self.state.game.preferences().with(self.player.profile.preferences)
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
    /// Ask what somebody hears from a place: `ask` gets the world with its walls and rooms.
    pub fn heard_from<R>(&self, ear: Ear, ask: impl FnOnce(&Around) -> R) -> R {
        let game = &self.state.game;
        let walls = |from, to, flat| sound::wall_in(game, from, to, flat);
        ask(&Around { world: game.world(), ear, walls: &walls, usual: self.settings.hearing })
    }
    /// What a picture takes from the game itself.
    pub fn live(&self) -> Live<'_> {
        Live { world: self.world(), past: &self.past, trail: &self.trail }
    }

    /// A recording gives the commands, and nobody else.
    pub fn is_played(&self) -> bool {
        self.script.is_some()
    }

    /// The last tick for which a recording gives the commands.
    #[cfg(not(feature = "packaged"))]
    pub fn played_until(&self) -> Option<Tick> {
        self.script.as_ref().map(|script| script.replay.until)
    }

    /// From now on write down for each tick what it asks for, gets and tells.
    #[cfg(not(feature = "packaged"))]
    pub fn heed(&mut self) {
        (self.heeded, self.state.heeds) = (Some(Box::default()), true);
    }

    pub fn send(&mut self, command: G::Command) {
        self.queue.push(command);
    }

    /// Compute one tick, if the game can go on.
    pub fn step(&mut self) {
        if self.broken.is_some() {
            return;
        }
        crate::works();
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
        if let Some((recorder, _, course)) = &mut self.recording {
            recorder.record(tick, &commands, &self.state);
            course.look(tick, &self.state.game);
        }
        if let Some(recorder) = &mut self.black_box {
            recorder.record(tick, &commands, &self.state);
        }
        self.controls.end_tick();
        self.listen();
        self.aim();
        self.look_for_problems();
    }

    /// Where a place of the world is on the canvas, as the player sees it now.
    pub fn on_canvas(&mut self, place: Vec3) -> Result<Vec2> {
        self.aim();
        let size = self.controls.size;
        let shown = |place: Vec3| format!("{:.2}, {:.2}, {:.2}", place.x(), place.y(), place.z());
        let at = match (&self.controls.flat, &self.controls.eye) {
            (Some(flat), _) => Some(flat.to_canvas(Vec2::new(place.x() as f32, place.y() as f32))),
            (None, Some(eye)) => eye.project(place, size),
            (None, None) => return Err(Fault::new("nobody looks at this world").fix("give the scene a camera")),
        };
        at.filter(|at| (0. ..=size.x()).contains(&at.x()) && (0. ..=size.y()).contains(&at.y())).ok_or_else(|| {
            Fault::new(format!("the place {} is not in the picture", shown(place))).fix("`shot` shows what is")
        })
    }

    /// Nobody draws, or nobody has yet, and an agent points into the scene all the same.
    fn aim(&mut self) {
        let Some(world) = self.state.game.world() else { return };
        // What a picture has shown counts more than a plain camera: `draw` can have taken another one.
        if self.controls.eye == self.aimed {
            self.aimed = rig::placed(world);
            self.controls.eye = self.aimed;
        }
        if !self.smooth {
            self.controls.eye = rig::eye(world).or(self.controls.eye);
            if world.first::<Camera2>().is_some() {
                let size = self.controls.size;
                let look = View2::of(world, None, [size.x as u32, size.y as u32]);
                self.controls.flat = Some(plane::on_canvas(&look, 1.));
            }
        }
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
        let library = &self.state.base.library;
        faults.extend(crate::materials::problems(world, library));
        if all {
            faults.extend(crate::effects::problems(world, library));
            faults.extend(crate::ground::problems(world, &self.state.base));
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
        let mut faults = self.problems(all);
        // Also of the files that a figure needs, which only a picture would tell otherwise.
        faults.extend(self.state.base.library.take_faults());
        for fault in faults {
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
        let texts = std::mem::take(&mut self.files.texts_changed);
        if texts {
            library.refresh();
        }
        library.poll();
        let wrong = if texts { self.state.base.read_files() } else { Vec::new() };
        wrong.iter().for_each(|fault| self.fault(fault));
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
        if let Some(world) = game.world_mut() {
            crate::ground::settle(world, base);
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
        if self.controls.eye.is_none() {
            self.aim();
        }
        #[cfg(not(feature = "packaged"))]
        if self.heeded.is_some() {
            self.controls.asks.get_mut().heard = Some(Heard::default());
        }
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
        #[cfg(not(feature = "packaged"))]
        if let Some(heeded) = &mut self.heeded {
            heeded.commands = commands.iter().map(Reflect::to_value).collect();
        }
        if let Some(counted) = &mut self.counted {
            for name in commands.iter().filter_map(|command| agentengine_reflect::variant(command)) {
                *counted.entry(name).or_default() += 1;
            }
        }
        self.state.step(tick, commands);
    }

    /// Take what the tick has told.
    fn listen(&mut self) {
        let mut told = std::mem::take(&mut self.state.told);
        #[cfg(not(feature = "packaged"))]
        if let Some(heeded) = &mut self.heeded {
            heeded.listen(&told, self.controls.asks.get_mut());
        }
        let world = self.state.game.world();
        let library = &self.state.base.library;
        let asked = Asked { music: told.music.as_ref(), heat: told.heat, stingers: &told.stingers };
        let sounds = std::mem::take(&mut told.sounds);
        let (cues, heard) = self.now.hear(world, self.tick, sounds, asked, library);
        let missing = self.now.problems(world, &cues, &told.stingers, library);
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
            self.sounds.extend(cues);
            self.stingers.append(&mut told.stingers);
        }
        for rumble in told.rumbles {
            self.remember(json!({"level": "debug", "rumble": rumble.to_value()}));
            if self.rumbles.len() < 64 {
                self.rumbles.push(rumble);
            }
        }
        if told.kept && !self.borrowed {
            self.player.keep(&self.state.kept);
        }
        self.write_player();
        self.marks = told.marks;
        self.places.cut(&told.cuts);
        told.cuts.iter().for_each(|entity| self.past.forget(*entity));
        self.cuts = told.cuts;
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
                Ask::Save { name, about, picture } => {
                    let saved = Saved { name: name.clone(), about, when: saves::now(), ..Saved::default() };
                    let make = self.to_save(&saved);
                    self.saves.borrow_mut().write(saved, make);
                    if picture {
                        self.unseen.push(name);
                    }
                    Ok(())
                }
                Ask::Delete(name) => self.saves.borrow_mut().delete(&name),
                Ask::Load(name) => match self.read_save(&name) {
                    Some(bytes) => {
                        let done = self.load(&bytes);
                        if let Err(fault) = &done {
                            self.saves.borrow_mut().fail(&name, &fault.cause);
                        }
                        done
                    }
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
        self.look_at_saves(false);
    }
    fn read_save(&self, name: &str) -> Option<Vec<u8>> {
        self.saves.borrow_mut().read(name)
    }
    /// Tell which saved games could not be written. They are written beside the ticks, and with `wait` all are done.
    pub fn look_at_saves(&mut self, wait: bool) {
        let faults = self.saves.borrow_mut().take_faults(wait);
        faults.iter().for_each(|fault| self.fault(fault));
    }
    /// Nobody hears or feels what the ticks have asked for.
    pub fn forget_told(&mut self) {
        self.sounds.clear();
        self.stingers.clear();
        self.rumbles.clear();
    }
    /// Now and then what the player has changed goes to the disk.
    pub fn write_player(&mut self) {
        if let Err(fault) = self.player.write() {
            self.once(&fault);
        }
    }

    pub fn remember(&mut self, event: Value) {
        if self.log.len() == LOG {
            self.log.pop_front();
        }
        self.log.push_back((self.tick, event));
    }
    /// What the game has told in the last tick, in short. Sounds and other details are left out.
    pub fn told_last(&self) -> Vec<String> {
        let last = self.log.iter().rev().take_while(|(tick, _)| *tick == self.tick).map(|(_, event)| event);
        let loud = last.filter(|event| event["level"] != "debug");
        let text = |event: &Value| event["text"].as_str().map_or_else(|| event.to_string(), str::to_owned);
        let short = |text: String| match text.char_indices().nth(80) {
            Some((end, _)) => format!("{}..", &text[..end]),
            None => text,
        };
        let mut told: Vec<String> = loud.map(|event| short(text(event).replace('\n', " "))).collect();
        told.reverse();
        told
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
    /// How long the last tick took.
    pub fn last_time(&self) -> Duration {
        self.times.back().copied().unwrap_or_default()
    }
    pub fn times(&self) -> Vec<Duration> {
        self.times.iter().copied().collect()
    }

    /// A value of a component has changed without a command, and everything is still where it was. What was recorded does
    /// not lead to it.
    pub fn tuned(&mut self) {
        self.black_box = None;
        self.edits += 1;
        self.edited_at = Some(self.tick);
        self.begun = Begun::Later;
        self.broken = None;
    }
    /// The state changed without a command, so what was recorded does not lead to it.
    pub fn edited(&mut self) {
        self.tuned();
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

    /// The state with its tick and what the game has kept for the player. [`load`](Self::load) and `--state` take it.
    pub fn save(&self) -> Vec<u8> {
        whole(self.head(None), &self.state.game)
    }
    /// The same for a saved game of the player. Only a copy is made now, which takes a small part of the time.
    fn to_save(&self, saved: &Saved) -> Make {
        let head = self.head(Some(saved));
        match agentengine_reflect::copy_with(&self.state.game, reader(&self.base().types)) {
            Ok((game, _)) => Box::new(move || whole(head, &game)),
            // Whoever loads it hears what is wrong with it.
            Err(_) => {
                let text = whole(head, &self.state.game);
                Box::new(move || text)
            }
        }
    }
    /// What comes before the state. A game that a player has saved takes nothing back that the game has kept since.
    fn head(&self, saved: Option<&Saved>) -> String {
        let scenes = format!("{:016x}", self.base().scenes.hash());
        let mut text = json!({"game": G::NAME, "tick": self.tick.0, "seed": self.seed, "scenes": scenes}).to_string();
        // Not through a value: a world can be large.
        text.pop();
        match saved {
            Some(saved) => text.push_str(&saves::head(&saved.about, saved.when)),
            None => text.push_str(&format!(",\"kept\":{}", self.state.kept.to_json())),
        }
        text
    }

    fn can_jump(&self) -> Result<()> {
        if self.recording.is_none() {
            return Ok(());
        }
        Err(Fault::new("a recording is running, and it cannot jump to another state").fix("stop it first"))
    }
    /// Go on from another state.
    fn jump(&mut self, game: G, kept: Option<Kept>, tick: Tick, seed: u64) {
        self.state.game = game;
        if let Some(kept) = kept {
            // `restart` of the tool comes this way with what the player has kept themselves.
            self.borrowed = kept != self.player.kept();
            self.state.kept = kept;
        }
        (self.tick, self.seed) = (tick, seed);
        self.edited();
        self.trail.begin(self.state.game.world(), self.tick);
        self.now.jump(self.state.game.world());
    }
    /// Go on from where a copy of this session is.
    pub fn go_to(&mut self, copy: Self) -> Result<()> {
        self.can_jump()?;
        self.state.ran = copy.state.ran;
        self.script = copy.script;
        self.jump(copy.state.game, Some(copy.state.kept), copy.tick, copy.seed);
        Ok(())
    }

    pub fn load(&mut self, bytes: &[u8]) -> Result<()> {
        self.can_jump()?;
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
        let (tick, seed) = (saved["tick"].as_u64().unwrap_or(0), saved["seed"].as_u64().unwrap_or(self.seed));
        self.jump(state, Kept::from_json(&saved["kept"]), Tick(tick), seed);
        notes.iter().for_each(|note| self.note(note));
        let scenes = saved["scenes"].as_str().and_then(|hash| u64::from_str_radix(hash, 16).ok());
        if scenes.is_some_and(|hash| hash != self.base().scenes.hash()) {
            let cause = "warning: the scene files have changed since this state was saved, and it goes on without that";
            self.fault(&Fault::new(cause).fix("`scene NAME` or `run` begins anew with them"));
        }
        Ok(())
    }

    /// To come [`back_to`](Self::back_to).
    #[cfg(not(feature = "packaged"))]
    pub fn moment(&self) -> Moment<G> {
        Moment {
            game: self.state.game.clone(),
            kept: self.state.kept.clone(),
            ran: self.state.ran,
            tick: self.tick,
            seed: self.seed,
            controls: std::sync::Mutex::new(self.controls.clone()),
            aimed: self.aimed,
            saves: self.saves.borrow().kept(),
            profile: self.player.profile.clone(),
        }
    }
    /// Go on from there. For somebody who only plays: nothing is recorded, and saved games stay in memory.
    #[cfg(not(feature = "packaged"))]
    pub fn back_to(&mut self, moment: &Moment<G>) {
        self.state.game.clone_from(&moment.game);
        self.state.kept.clone_from(&moment.kept);
        self.state.told = Told::default();
        self.state.ran = moment.ran;
        (self.tick, self.seed) = (moment.tick, moment.seed);
        if let Ok(controls) = moment.controls.lock() {
            self.controls.clone_from(&controls);
        }
        self.aimed = moment.aimed;
        self.saves = shared(moment.saves.clone());
        self.player.profile.clone_from(&moment.profile);
        self.unseen.clear();
        self.edited();
        self.trail.begin(self.state.game.world(), self.tick);
        self.quit = false;
        self.queue.clear();
        self.log.clear();
        self.forget_told();
    }

    /// Start again in one of the scenes, or at the beginning.
    pub fn restart(&mut self, scene: Option<&str>) -> Result<()> {
        self.can_jump()?;
        for fault in self.files.read(false) {
            self.fault(&fault);
        }
        let base = self.state.base.again::<G>()?;
        for fault in base.check() {
            self.once(&fault);
        }
        let kept = self.player.kept();
        let (game, faults) = guard(|| first::<G>(self.seed, scene, &base, &kept))??;
        faults.iter().for_each(|fault| self.once(fault));
        self.files.scenes_changed = false;
        self.state = State::new(game, base, kept);
        self.borrowed = false;
        self.tick = Tick(0);
        self.edited();
        self.begun = Begun::Anew(scene.map(str::to_owned));
        self.asked = (scene.map(str::to_owned), self.loaded());
        self.trail.begin(self.state.game.world(), self.tick);
        // Whoever plays by names begins with free hands.
        self.controls.let_go();
        // Everything begins anew, the music too.
        self.now = Now::default();
        Ok(())
    }

    fn loaded(&self) -> Vec<String> {
        let all = self.state.game.world().map(agentengine_scene::loaded).unwrap_or_default();
        all.into_iter().map(|(name, _)| name).collect()
    }
    /// The scene to start in, to be where the player is now. `None` is the start of the game.
    pub fn scene(&self) -> Option<String> {
        let (asked, then) = &self.asked;
        let mut now = self.loaded();
        // The game has gone on to another one by itself, or a saved game has brought it.
        let is_other = now != *then && now.len() == 1 && self.base().names::<G>().contains(&now[0]);
        if is_other { now.pop() } else { asked.clone() }
    }
    /// The scene that is seen, also when the game has begun in it by itself. `None` with none, or with several.
    pub(crate) fn seen(&self) -> Option<String> {
        self.scene().or_else(|| {
            let mut now = self.loaded();
            now.pop().filter(|one| now.is_empty() && self.base().names::<G>().contains(one))
        })
    }

    pub fn record(&mut self) -> Result<()> {
        if self.broken.is_some() {
            return Err(Fault::new("the game has stopped").fix("load a state or a scenario first"));
        }
        let begun = if self.tick == Tick(0) { self.begun.clone() } else { Begun::Later };
        let mut course = Course::default();
        course.look(self.tick, &self.state.game);
        self.recording = Some((Recorder::new(self.seed, self.tick, &self.state, EVERY), begun, course));
        Ok(())
    }
    pub fn finish(&mut self) -> Result<Replay> {
        let (recorder, begun, _) = self.recording.take().ok_or_else(|| Fault::new("no recording is running"))?;
        Ok(recording::complete(recorder.finish(&self.state), &begun, &self.state.game))
    }
    /// How it stands in the game that is recorded.
    pub fn course(&self) -> Option<&Course> {
        self.recording.as_ref().map(|(_, _, course)| course)
    }
    /// Everything since the start or the last edit.
    pub fn recorded(&self) -> Option<Replay> {
        let replay = self.black_box.clone()?.finish(&self.state);
        let begun = if replay.from == Tick(0) { self.begun.clone() } else { Begun::Later };
        Some(recording::complete(replay, &begun, &self.state.game))
    }

    /// Play the commands of a recording instead of listening to the keys.
    pub fn play(&mut self, replay: Replay) -> Result<()> {
        replay.verify()?;
        if !same_scenes(&replay, self.base()) {
            self.note("the scene files have changed since the recording");
        }
        self.state = State::restore_replay(replay.seed, &replay.start)?;
        self.borrowed = true;
        (self.seed, self.tick) = (replay.seed, replay.from);
        self.edited();
        self.trail.begin(self.state.game.world(), self.tick);
        self.script = Some(Script { replay, next: 0, differs: false });
        Ok(())
    }
    /// The step of `tick` did not come back. Leave everything that helps to find out why.
    fn stop(&mut self, fault: Fault, tick: Tick, commands: &[G::Command]) {
        let recording = self.recording.take().map(|(recorder, ..)| recorder);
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
            let mut player = agentengine_sim::Player::<State<G>>::new(replay).ok()?;
            while player.tick().next() < tick {
                player.step().ok()?;
                if began.elapsed() > Duration::from_secs(2) {
                    return None;
                }
            }
            Some(json!({"game": G::NAME, "tick": player.tick().0, "seed": self.seed,
                "kept": player.sim().kept.to_json(), "state": player.sim().game.to_save()}))
        });
        let state = before.ok().flatten().and_then(|state| {
            let file = folder.join(format!("{name}.state.json"));
            std::fs::write(&file, state.to_string()).ok()?;
            Some(file.display().to_string())
        });
        Ok((file.display().to_string(), state))
    }

    /// Those of the code, then `input.toml` of the game, then what the player has changed.
    pub fn read_bindings(&mut self) {
        let mut bindings = self.settings.bindings.clone();
        let read = |bindings: &mut Bindings, file: PathBuf| match std::fs::read_to_string(&file) {
            Ok(text) => bindings.read(&file.display().to_string(), &text).err(),
            Err(_) => None,
        };
        if let Some(fault) = read(&mut bindings, self.state.base.folder.join("input.toml")) {
            self.fault(&fault);
        }
        // The player had a file of their own for the keys, before there was one for everything.
        let old = self.player.file().filter(|_| !self.player.known).map(|file| file.with_file_name("input.toml"));
        if let Some(old) = old.filter(|old| old.is_file()) {
            let mut theirs = bindings.clone();
            if let Some(fault) = read(&mut theirs, old) {
                self.fault(&fault);
            }
            self.player.change(|profile| profile.keys = bindings.changes(&theirs));
            self.player.known = true;
        }
        if let Err(fault) = bindings.check() {
            self.fault(&fault);
            return;
        }
        self.usual = Arc::new(bindings);
        let keys = self.player.profile.keys.clone();
        self.take_keys(keys);
    }
    /// The keys of the game with those that the player has changed. One that cannot be is left out.
    fn take_keys(&mut self, keys: BTreeMap<String, Vec<String>>) {
        let mut bindings = (*self.usual).clone();
        for (name, sources) in keys {
            let mut next = bindings.clone();
            next.change(&name, sources);
            match next.check() {
                Ok(()) => bindings = next,
                Err(fault) => self.once(&fault),
            }
        }
        if let Err(fault) = self.controls.set_bindings(bindings) {
            self.fault(&fault);
        }
    }
    /// The player wants these from now on.
    fn want_keys(&mut self, bindings: &Bindings) {
        let keys = self.usual.changes(bindings);
        self.player.change(|profile| profile.keys.clone_from(&keys));
        self.take_keys(keys);
    }

    /// Somebody else has played for a while, and the settings of the player are none of their business.
    #[cfg(not(feature = "packaged"))]
    pub(crate) fn settle(&mut self, settings: &Profile) {
        if self.player.profile.preferences != settings.preferences {
            self.player.change(|profile| profile.preferences = settings.preferences);
        }
        if self.player.profile.keys != settings.keys {
            self.player.change(|profile| profile.keys.clone_from(&settings.keys));
            self.take_keys(settings.keys.clone());
        }
    }

    fn rebind(&mut self, changes: Vec<(String, Vec<String>)>) {
        match self.controls.rebound(changes) {
            Ok(bindings) => self.want_keys(&bindings),
            Err(fault) => self.fault(&fault),
        }
    }

    /// The same for a picture of the game.
    pub fn grip(&self) -> Grip {
        Grip {
            device: self.controls.device(),
            gamepad: self.gamepad,
            bindings: self.controls.share_bindings(),
            labels: Arc::new(self.player.profile.labels.clone()),
        }
    }

    /// What the widgets of [`crate::Pages`] need, for the frames of an interface.
    pub fn lend(&self) -> Lent {
        Lent {
            now: self.controls.share_bindings(),
            usual: self.usual.clone(),
            labels: Arc::new(self.player.profile.labels.clone()),
            device: self.controls.device(),
            gamepad: self.gamepad,
            preferences: self.player.profile.preferences,
            kept: self.state.kept.clone(),
            saves: self.saves.clone(),
            listed: false,
            rebound: false,
            changed: false,
            faults: Vec::new(),
        }
    }
    /// What the player has done with it.
    pub fn take_back(&mut self, lent: Lent) {
        lent.faults.iter().for_each(|fault| self.once(fault));
        if lent.rebound {
            self.want_keys(&lent.now);
        }
        if lent.changed {
            let before = self.player.profile.preferences;
            self.player.change(|profile| profile.preferences = lent.preferences);
            if before.rumble != lent.preferences.rumble {
                // So that they feel what they choose.
                self.rumbles.push(Rumble { strong: 0.6, weak: 0.6, seconds: 0.2, curve: RumbleCurve::Steady });
            }
        }
        self.write_player();
    }

    /// The player as an agent sees them: the settings, the changed keys and what is kept.
    pub fn show_player(&self) -> Value {
        let mut shown = self.player.profile.to_value();
        shown["kept"] = self.state.kept.to_json();
        shown["file"] = json!(self.player.file().map(|file| file.display().to_string()));
        shown
    }
    /// Change one of them by its path, such as `preferences/volume`, `kept/levels` or `keys/jump`.
    pub fn change_player(&mut self, path: &str, value: &Value) -> Result<()> {
        let mut next = self.player.profile.clone();
        next.kept = self.state.kept.to_map();
        agentengine_reflect::write_value(&mut next, path, value)?;
        let mut bindings = (*self.usual).clone();
        for (name, sources) in &next.keys {
            if self.usual.sources_of(name).is_none() {
                return Err(self.controls.unknown(name));
            }
            bindings.change(name, sources.clone());
        }
        bindings.check()?;
        let kept = Kept::from_map(&next.kept);
        if kept == self.state.kept {
            // What a recording has brought along is not that of the player.
            next.kept.clone_from(&self.player.profile.kept);
        } else {
            if self.recording.is_some() {
                return Err(Fault::new("a recording is running, and it cannot follow this").fix("stop it first"));
            }
            self.state.kept = kept;
            self.borrowed = false;
            // What was recorded does not lead here.
            self.black_box = None;
            self.edits += 1;
            self.begun = Begun::Later;
        }
        let keys = next.keys.clone();
        self.player.change(|profile| *profile = next);
        self.take_keys(keys);
        self.write_player();
        Ok(())
    }

    /// The same game at the same moment, to look into its future without changing it.
    pub fn copy(&self) -> Result<Self> {
        self.again(|game, reader| agentengine_reflect::copy_with(game, reader))
    }
    /// The same, really saved and loaded.
    pub fn saved(&self) -> Result<Self> {
        self.again(|game, reader| agentengine_reflect::load_with(&agentengine_reflect::save(game), reader))
    }
    fn again(&self, make: impl FnOnce(&G, Reader) -> Result<(G, Vec<String>)>) -> Result<Self> {
        let base = self.base().clone();
        let (game, _) = make(&self.state.game, reader(&base.types))?;
        let mut state = Self::from_state(State::new(game, base, self.state.kept.clone()), self);
        state.queue.clone_from(&self.queue);
        Ok(state)
    }
    /// The same with other hands on the controls, and without the commands that wait.
    pub fn copy_with(&self, controls: Controls) -> Result<Self> {
        let mut copy = self.copy()?;
        copy.controls = controls;
        copy.queue.clear();
        Ok(copy)
    }
    /// Whoever sits at the keys plays on, and no longer a recording.
    pub fn set_free(&mut self) {
        self.script = None;
    }
    /// What the player does and sends before the next tick, taken from another run of the same game.
    pub fn take_over(&mut self, controls: Controls, commands: Vec<G::Command>) {
        (self.controls, self.queue) = (controls, commands);
    }
    /// The commands that wait for the next tick.
    pub fn waiting(&self) -> &[G::Command] {
        &self.queue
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
            aimed: None,
            poses: Poses::new(),
            smooth: false,
            trail: other.trail.branch(),
            previous: None,
            view: None,
            sounds: Vec::new(),
            stingers: Vec::new(),
            rumbles: Vec::new(),
            gamepad: other.gamepad,
            now: Now::default(),
            marks: other.marks.clone(),
            cuts: Vec::new(),
            edits: 0,
            edited_at: None,
            quit: false,
            broken: other.broken.clone(),
            saves: shared(other.saves.borrow().branch()),
            unseen: Vec::new(),
            player: other.player.copy(),
            borrowed: other.borrowed,
            usual: other.usual.clone(),
            loud: false,
            talks: false,
            queue: Vec::new(),
            counted: None,
            #[cfg(not(feature = "packaged"))]
            heeded: None,
            black_box: None,
            keeps: false,
            recording: None,
            begun: Begun::Later,
            asked: (None, Vec::new()),
            script: other.script.as_ref().map(|s| Script { replay: s.replay.clone(), next: s.next, differs: true }),
            played: false,
            log: VecDeque::new(),
            times: VecDeque::new(),
            settings: Settings::of::<G>(),
        }
    }
}

/// The text of a file: what comes before the state, and the state.
fn whole(mut head: String, game: &impl Game) -> Vec<u8> {
    head.push_str(",\"state\":");
    head.push_str(&game.to_save().to_string());
    head.push('}');
    head.into_bytes()
}

fn event_of(fault: &Fault) -> Value {
    let level = if agentengine_scene::is_warning(fault) { "warn" } else { "error" };
    json!({"level": level, "text": fault.to_string()})
}

/// The first state of a game, and what else was wrong.
pub(crate) fn first<G: Game>(seed: u64, scene: Option<&str>, base: &Base, kept: &Kept) -> Result<(G, Vec<Fault>)> {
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
    let mut start = Start::new(seed, scene, base, kept);
    let mut game = G::new(&mut start).map_err(shown)?;
    if let Some(world) = game.world_mut() {
        crate::ground::settle(world, base);
    }
    // The file was asked for, and the game has shown something else.
    if let Some(scene) = &start.scene
        && base.has_scene(scene)
        && !base.own_names::<G>().contains(scene)
        && !game.world().is_some_and(|world| agentengine_scene::loaded(world).iter().any(|(name, _)| name == scene))
    {
        return Err(Fault::new(format!("the game did not load the scene file `{scene}`")).fix(
            "make the world in `Game::new` with `start.load(\"the usual scene\")`, which loads the one asked for",
        ));
    }
    Ok((game, start.faults))
}
