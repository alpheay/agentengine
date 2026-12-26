//! What a game is, and what it gets to work with.
use crate::base::{Base, shown};
use crate::bot::Bot;
use crate::controls::{Bindings, Controls};
use crate::cursor::Cursors;
use crate::frame::{Frame, Marks};
use crate::player::{Kept, Preferences};
use crate::rig;
use crate::rumble::{Rumble, RumbleCurve};
use crate::sound::Hearing;
use crate::tuning::Tuning;
use crate::view::View;
use agentengine_core::{Color, Fault, Reload, Result, Tick, Vec2, Vec3};
use agentengine_reflect::{Reflect, Value, closest};
use agentengine_scene::{Changes, Scenes};
use agentengine_sprite::AnimationEvent;
use agentengine_ui::{Theme, Ui};
use agentengine_world::{Entity, Random, Types, World};
use std::fmt::Display;
use std::path::Path;

/// A game: its state, what may be asked of it, and how it is shown.
///
/// Only [`new`](Self::new) and [`step`](Self::step) are needed. The type itself is the whole state, so whatever
/// influences a later tick is one of its fields.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a game",
    label = "needs `Game`",
    note = "write `impl Game for {Self}` with `NAME`, `Command`, `new` and `step`, and derive `Clone` and `Reflect`"
)]
pub trait Game: Reflect + Clone + 'static {
    /// For files and the socket: letters, digits and `-`.
    const NAME: &'static str;

    /// What a player can ask for. The keys, agents and recordings all speak in commands. `()` for a game
    /// without any.
    type Command: Reflect + Clone + 'static;

    /// The title, the keys, the tuning tables.
    fn settings(_settings: &mut Settings) {}

    /// The components of the game, and those of the libraries that it uses. Those of this crate are there.
    fn types(_types: &mut Types) {}

    /// The names that `start.scene` can have, beside those of the scene files. Agents can jump to them while the
    /// game runs. Levels in files of your own are named by `types.files::<Level>("levels").scenes_in("levels")`.
    fn scenes() -> Vec<String> {
        Vec::new()
    }

    /// The first state, from nothing but `start`.
    fn new(start: &mut Start) -> Result<Self>;

    /// Compute the next tick. The same state and commands must give the same result: no clock, no
    /// `HashMap`, no random numbers but those of the state.
    fn step(&mut self, step: &mut Step<Self::Command>);

    /// The entities to draw. A game that draws everything by itself has none.
    fn world(&self) -> Option<&World> {
        None
    }

    /// The same to change it. With this, figures and sprites move, cameras follow, effects end, and scene files change
    /// the entities while the game runs.
    fn world_mut(&mut self) -> Option<&mut World> {
        None
    }

    /// Turn what the player does into commands. Called once before every tick. Nothing can be changed here,
    /// so that a recording holds everything.
    fn controls(&self, _input: &Controls, _send: &mut Vec<Self::Command>) {}

    /// Whatever is not an entity: score, menus, the camera that follows.
    fn draw(&self, _frame: &mut Frame) {}

    /// Menus, dialogs and whatever else the player clicks, over what [`draw`](Self::draw) shows. It is described anew
    /// for every picture. What the player does with it is sent as commands:
    ///
    /// ```
    /// # use agentengine_game::prelude::*;
    /// # #[derive(Clone, Reflect)] enum Command { Play, Volume(f32) }
    /// # #[derive(Clone, Reflect)] struct Pong { paused: bool, volume: f32 }
    /// # impl Game for Pong {
    /// #     const NAME: &str = "pong";
    /// #     type Command = Command;
    /// #     fn new(_: &mut Start) -> Result<Self> { Ok(Self { paused: true, volume: 1. }) }
    /// #     fn step(&mut self, _: &mut Step<Command>) {}
    /// fn preferences(&self) -> Preferences {
    ///     Preferences { volume: self.volume, ..Preferences::default() }
    /// }
    /// fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
    ///     if self.paused {
    ///         ui.anchor(Anchor::Center).width(320).id("menu").panel(|ui| {
    ///             ui.heading("Paused");
    ///             let mut volume = self.volume;
    ///             if ui.slider("Volume", &mut volume, 0.0..=1.0).changed() {
    ///                 send.push(Command::Volume(volume));
    ///             }
    ///             if ui.primary().button("Play").clicked() || ui.back() {
    ///                 send.push(Command::Play);
    ///             }
    ///         });
    ///     }
    /// }
    /// # }
    /// # let mut play = Play::<Pong>::new(1).unwrap();
    /// # play.act("menu/volume", "set", 0.5).unwrap();
    /// # play.click("menu/play").unwrap();
    /// # assert!(play.shows("Paused").unwrap());
    /// ```
    ///
    /// The game does not get the keys and clicks that a widget has used.
    fn ui(&self, _ui: &mut Ui, _send: &mut Vec<Self::Command>) {}

    /// What the pointer does in the window. Without a word from the game it is captured while a [`Rig`](crate::Rig) is
    /// seen that the mouse turns, and visible otherwise. A menu needs `Mouse::Visible`.
    fn mouse(&self) -> Mouse {
        rig::mouse(self.world())
    }

    /// How loud, how large and so on this game is by itself. The player has a say of their own, which is multiplied
    /// with this: [`ui.preferences`](crate::Pages::preferences) puts it on a page and keeps it apart from the state.
    fn preferences(&self) -> Preferences {
        Preferences::default()
    }

    /// How fast the time of the game goes: 0.3 is slow motion, 1 as usual. Each tick stays the same, there are only fewer
    /// of them in a second, and the picture stays smooth between them. So a recording and a test see no difference, and
    /// something that counts ticks takes longer.
    ///
    /// Whatever depends on it belongs into the state, such as the ticks for which it lasts:
    /// `if self.slow > 0 { 0.3 } else { 1. }`
    fn speed(&self) -> f64 {
        1.
    }

    /// Which way the player looks, if the mouse turns that. [`Frame::view`] is this one at the moment of a picture.
    /// Without a word from the game it is that of the [`Rig`](crate::Rig).
    fn view(&self) -> Option<View> {
        rig::view(self.world())
    }

    /// What `agentengine playtest` cannot know: when the game is won or lost, what counts, and if you like, what a
    /// player would do now. The bots ask after every few ticks. Nothing here changes the game.
    ///
    /// ```
    /// # use agentengine_game::prelude::*;
    /// # #[derive(Clone, Default, Reflect, Component)] struct Foe {}
    /// # #[derive(Clone, Reflect)] struct Yard { world: World, won: bool, falls: u32, coins: u32 }
    /// # impl Game for Yard {
    /// #     const NAME: &str = "yard";
    /// #     type Command = ();
    /// #     fn new(start: &mut Start) -> Result<Self> {
    /// #         Ok(Self { world: start.world(), won: false, falls: 0, coins: 0 })
    /// #     }
    /// #     fn step(&mut self, _: &mut Step<()>) {}
    /// fn playtest(&self, bot: &mut Bot) {
    ///     bot.won(self.won);
    ///     bot.deaths(self.falls);
    ///     bot.score(self.coins);
    ///     // A goal of its own: walk to the nearest foe and strike.
    ///     if let Some((_, foe)) = bot.nearest::<Foe>(&self.world) {
    ///         bot.go(foe);
    ///         if bot.distance(foe) < 1.5 {
    ///             bot.press("strike");
    ///         }
    ///     }
    /// }
    /// # }
    /// ```
    fn playtest(&self, _bot: &mut Bot) {}

    /// `Some(self.clone())` lets `draw` see the state of the tick before with
    /// [`Frame::previous`], to draw between the two. Entities do not need it.
    fn previous(&self) -> Option<Self> {
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mouse {
    #[default]
    Visible,
    Hidden,
    /// Hidden and kept in place, for looking around with [`Controls::motion`].
    Captured,
}

/// How a game presents itself. The defaults are usable.
pub struct Settings {
    /// Of the window.
    pub title: String,
    /// Of the window, and of a picture without one, in pixels.
    pub size: [u32; 2],
    /// The part of the canvas that is always visible. A wider or higher window shows more of it.
    pub canvas: [f32; 2],
    pub bindings: Bindings,
    /// They are read again when their files change. Paths count from the folder of the game.
    pub tables: Vec<&'static dyn Reload>,
    /// Behind a flat game.
    pub background: Color,
    /// The names that the game asks for with [`Frame::overlay`], so that agents can find them.
    pub overlays: Vec<String>,
    /// `false` keeps shadows, glow, air and edges simple and leaves occlusion out, for a slow computer.
    pub fine: bool,
    /// Draw large soft effects with half the pixels where many cover each other, as in the smoke of a large fight. That
    /// takes about half the time, and the difference only shows in an enlarged picture. New games have it on.
    pub quick_effects: bool,
    /// Stand still while the player looks at another window.
    pub pauses: bool,
    /// Colors and sizes of the interface: `Some(&THEME)` with
    /// `static THEME: Tuning<Theme> = Tuning::new("theme.toml", include_str!("../theme.toml"));`
    pub theme: Option<&'static Tuning<Theme>>,
    /// Pictures in place of the pointer of the system, see [`Cursors`](crate::Cursors).
    pub cursors: Option<&'static Tuning<Cursors>>,
    /// The quiet clicks of buttons and menus.
    pub ui_sounds: bool,
    /// Walls and rooms change what is heard, in all scenes that do not say it themselves.
    pub hearing: Option<Hearing>,
    /// The key that opens the panel with sliders for the values of the game, for whoever makes it. A game that uses this
    /// key itself keeps it. Empty switches the panel off, also for both sticks of a gamepad pressed together.
    pub tune_key: String,
    /// Have the panel in a build for players too. It writes no files there.
    pub tune_exported: bool,
}

impl Settings {
    pub(crate) fn of<G: Game>() -> Self {
        let mut title: String = G::NAME.replace(['-', '_'], " ");
        if let Some(first) = title.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        let mut settings = Self {
            title,
            size: [1280, 720],
            canvas: [1600., 900.],
            bindings: Bindings::default(),
            tables: Vec::new(),
            background: Color::rgb(0.09, 0.1, 0.12),
            overlays: Vec::new(),
            fine: true,
            quick_effects: false,
            pauses: false,
            theme: None,
            cursors: None,
            ui_sounds: true,
            hearing: None,
            tune_key: "f1".into(),
            tune_exported: false,
        };
        G::settings(&mut settings);
        settings.tables.extend(settings.theme.map(|theme| theme as &dyn Reload));
        settings.tables.extend(settings.cursors.map(|cursors| cursors as &dyn Reload));
        settings
    }
}

/// Everything that a first state may depend on.
pub struct Start {
    pub seed: u64,
    /// From `--scene`, or from an agent. One of [`Game::scenes`] or a scene file.
    pub scene: Option<String>,
    /// Made from the seed. Keep it in the state.
    pub random: Random,
    pub(crate) base: Base,
    pub(crate) kept: Kept,
    pub(crate) faults: Vec<Fault>,
}

impl Start {
    pub(crate) fn new(seed: u64, scene: Option<&str>, base: &Base, kept: &Kept) -> Self {
        base.library.begin();
        Self {
            seed,
            scene: scene.map(str::to_owned),
            random: Random::new(seed),
            base: base.clone(),
            kept: kept.clone(),
            faults: Vec::new(),
        }
    }

    /// The `title` of the settings.
    pub fn title(&self) -> &str {
        &self.base.title
    }

    /// An empty world that knows all components by name. `World::new` does not.
    pub fn world(&self) -> World {
        self.base.world()
    }

    /// A world with the entities of a scene file: the one that was asked for with `--scene`, or else
    /// `assets/scenes/<usual>.toml`.
    pub fn load(&self, usual: &str) -> Result<World> {
        let asked = self.scene.as_deref().filter(|name| self.base.has_scene(name));
        let name = asked.unwrap_or(usual);
        if !self.base.has_scene(name) {
            let fault = Fault::new("there is no such scene file").at(format!("assets/scenes/{name}.toml"), 0);
            return Err(if self.base.scenes.scenes().next().is_none() {
                fault.fix(format!(
                    "write it below {}, or make the entities with `start.world()`",
                    self.base.folder.display()
                ))
            } else {
                fault.fix(closest(name, self.base.scenes.scenes()))
            });
        }
        let mut world = self.world();
        self.base.scenes.load(&mut world, name).map_err(shown)?;
        Ok(world)
    }
    /// Make an entity from `assets/prefabs/<prefab>.toml`, see [`Step::spawn`].
    pub fn spawn(&self, world: &mut World, prefab: &str, name: &str, changes: impl Into<Changes>) -> Result<Entity> {
        self.base.scenes.spawn(world, prefab, name, changes).map_err(shown)
    }
    /// What [`Step::keep`] has kept for this player, in an earlier game too: `start.kept::<u32>("levels")`. `None` for
    /// a new player.
    pub fn kept<T: Reflect>(&mut self, name: &str) -> Option<T> {
        self.kept.read(name).unwrap_or_else(|fault| {
            self.faults.push(fault);
            None
        })
    }

    /// All scene files, for everything else that they can do.
    pub fn files(&self) -> &Scenes {
        &self.base.scenes
    }

    /// The folder of the game.
    pub fn folder(&self) -> &Path {
        &self.base.folder
    }
    /// A text file in the folder of the game, for a level or a dialogue. Name it `assets/<name>.toml`, or a build for
    /// players will not have it.
    pub fn read(&self, path: &str) -> Result<String> {
        // In the build for players the texts are in the pack.
        if let Some(asset) = path.strip_prefix("assets/")
            && cfg!(feature = "packaged")
            && let Some(assets) = crate::library::pack()?
        {
            return assets.get::<agentengine_assets::Text>(asset).map(|text| text.0.clone());
        }
        let folder = self.folder();
        std::fs::read_to_string(folder.join(path))
            .map_err(|e| Fault::from(e).at(path, 0).fix(format!("put the file into {}", folder.display())))
    }
}

/// Where a sound comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Place {
    /// As loud everywhere, for menus and music.
    #[default]
    Everywhere,
    At(Vec3),
    /// In a flat world. What is far from the middle of the picture is quieter.
    Flat(Vec2),
}
impl From<()> for Place {
    fn from((): ()) -> Self {
        Self::Everywhere
    }
}
impl From<Vec3> for Place {
    fn from(at: Vec3) -> Self {
        Self::At(at)
    }
}
impl From<Vec2> for Place {
    fn from(at: Vec2) -> Self {
        Self::Flat(at)
    }
}

/// A place in space or in a flat world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Space(Vec3),
    Flat(Vec2),
}
impl From<Vec3> for Spot {
    fn from(at: Vec3) -> Self {
        Self::Space(at)
    }
}
impl From<Vec2> for Spot {
    fn from(at: Vec2) -> Self {
        Self::Flat(at)
    }
}

/// A sound that a tick has made.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    /// A file below `assets`, or one of the engine, see [`SOUNDS`](crate::SOUNDS).
    pub name: String,
    pub place: Place,
    /// 1 is as recorded.
    pub volume: f32,
    /// 2 is an octave higher.
    pub pitch: f32,
    /// Farther away than this it is not heard. Without it 40 metres, or one and a half times the height of a flat
    /// picture.
    pub range: Option<f32>,
    /// Whose sound it is. Only the log and `inspect` tell it.
    pub by: Option<Entity>,
    /// Somebody speaks. The music makes room for it, and players can set its volume, see [`Preferences::speech`].
    pub speech: bool,
}
impl Sound {
    pub fn new(name: impl Into<String>, place: impl Into<Place>) -> Self {
        Self { name: name.into(), place: place.into(), volume: 1., pitch: 1., range: None, by: None, speech: false }
    }
}

/// What the program around the state is asked to do after a tick.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ask {
    Save { name: String, about: Value, picture: bool },
    Delete(String),
    Load(String),
    Quit,
}

/// Which parts of the engine this tick has called, see [`crate::hints`].
#[derive(Clone, Copy, Default)]
pub(crate) struct Ran {
    #[cfg(feature = "physics")]
    pub physics: bool,
    #[cfg(feature = "physics-flat")]
    pub physics2: bool,
    #[cfg(feature = "physics")]
    pub navigate: bool,
    pub navigate2: bool,
    /// Said that nothing shall move in this tick, see [`Step::waits`].
    pub waits: bool,
}
impl Ran {
    /// Whether there is something that can lie between an ear and a sound.
    pub fn has_walls(self) -> bool {
        let ran = [
            #[cfg(feature = "physics")]
            self.physics,
            #[cfg(feature = "physics-flat")]
            self.physics2,
        ];
        ran.contains(&true)
    }
    /// And what another tick has called.
    pub fn add(&mut self, other: Self) {
        #[cfg(feature = "physics")]
        {
            self.physics |= other.physics;
            self.navigate |= other.navigate;
        }
        #[cfg(feature = "physics-flat")]
        {
            self.physics2 |= other.physics2;
        }
        self.navigate2 |= other.navigate2;
        // This one is only about its own tick.
        self.waits = other.waits;
    }
}

/// What a tick tells the outside. It is not part of the state, so a recording does not repeat it.
#[derive(Clone, Default)]
pub(crate) struct Told {
    pub sounds: Vec<Sound>,
    /// `Some(None)` stops the music.
    pub music: Option<Option<String>>,
    pub heat: Option<f32>,
    pub stingers: Vec<String>,
    pub rumbles: Vec<Rumble>,
    /// Something was kept for the player.
    pub kept: bool,
    pub log: Vec<Value>,
    pub marks: Marks,
    /// The figures have moved in this tick already.
    pub animated: bool,
    pub cuts: Vec<Entity>,
    /// Every entity is one of them.
    pub cut_all: bool,
    pub asks: Vec<Ask>,
    pub faults: Vec<Fault>,
    /// What may be wrong.
    pub warnings: Vec<Fault>,
    /// What the game does not do, and why. `None` while nobody wants to know.
    pub refused: Option<Vec<(String, String)>>,
    pub ran: Ran,
}

/// One tick of a game.
pub struct Step<'a, C> {
    /// In the order in which they were given.
    pub commands: &'a [C],
    /// The one that is computed now. The first is 1.
    pub tick: Tick,
    /// How long a tick lasts: 1/60.
    pub seconds: f64,
    /// Since the start, by the count of ticks.
    pub time: f64,
    /// What the clips of sprites have reached at the beginning of this tick: the events of their sheets, and
    /// `finished`.
    pub sprite_events: &'a [AnimationEvent],
    pub(crate) told: &'a mut Told,
    pub(crate) base: &'a Base,
    pub(crate) kept: &'a mut Kept,
}

impl<C> Step<'_, C> {
    /// To begin again: `*self = Self::new(&mut step.start(self.random.bits(), None))?`. The ticks go on counting.
    pub fn start(&self, seed: u64, scene: Option<&str>) -> Start {
        Start::new(seed, scene, self.base, self.kept)
    }

    /// Make an entity from `assets/prefabs/<prefab>.toml`, for example
    /// `step.spawn(&mut self.world, "bullet", "", at)`.
    ///
    /// The name can be empty. `changes` is what is different in this one: `()`, a place as `Vec3`, `Vec2` or
    /// `Transform`, or `json!({"health": {"now": 5}})`. After a mistake nothing is made, and the log tells why.
    ///
    /// A `Transform` takes the place of the whole one in the prefab, also of its size. A `Vec3` or `Vec2` leaves the
    /// size and the direction as they are, and so does `json!({"transform": {"rotation": [0, 90, 0]}})`.
    pub fn spawn(
        &mut self,
        world: &mut World,
        prefab: &str,
        name: &str,
        changes: impl Into<Changes>,
    ) -> Option<Entity> {
        let made = self.base.scenes.spawn(world, prefab, name, changes);
        made.map_err(|fault| self.told.faults.push(shown(fault))).ok()
    }
    /// Add the entities of a scene file to the world. The others stay: `agentengine_scene::unload` removes those of
    /// a scene. After a mistake nothing is added, and the log tells why.
    pub fn load_scene(&mut self, world: &mut World, name: &str) -> bool {
        let made = self.base.scenes.load(world, name);
        made.map_err(|fault| self.told.faults.push(shown(fault))).is_ok()
    }

    /// Play a sound: a file below `assets` such as `hit.wav`, or without an ending one that the engine makes,
    /// such as `hit`, `jump` or `coin`. The place is a `Vec3`, a `Vec2` in a flat world, or `()` for everywhere.
    /// Where there are files `hit-1.wav`, `hit-2.wav` and so on, `hit` is one after the other in changing order.
    ///
    /// Change the sound that comes back to vary it: `step.sound("hit", at).pitch = 1.2;`
    ///
    /// Steps, jumps, landings and hits need no code: give the entity [`Sounds`](crate::Sounds). A sound that goes on
    /// is a [`SoundSource`](crate::SoundSource).
    pub fn sound(&mut self, name: &str, place: impl Into<Place>) -> &mut Sound {
        let at = self.told.sounds.len();
        self.told.sounds.push(Sound::new(name, place));
        &mut self.told.sounds[at]
    }
    /// The same for somebody who speaks: the music gets quieter for that long.
    pub fn speech(&mut self, name: &str, place: impl Into<Place>) -> &mut Sound {
        let sound = self.sound(name, place);
        sound.speech = true;
        sound
    }
    /// Loop this music until other music or [`silence`](Self::silence): a file below `assets`, or a piece with layers,
    /// `forest` for `assets/music/forest.toml`. Naming the one that plays changes nothing. A piece with a tempo goes over
    /// into the next one at a bar.
    ///
    /// Music of a scene needs no code: `music = { name = "forest" }` on an entity, see [`Music`](crate::Music). That wins.
    pub fn music(&mut self, name: &str) {
        self.told.music = Some(Some(name.into()));
    }
    /// From 0, calm, to 1, a fight: which layers of the music are heard. It stays until the next call.
    pub fn heat(&mut self, heat: f32) {
        self.told.heat = Some(heat);
    }
    /// A short sound on the next beat of the music: one of its `[stingers]`, or a sound.
    pub fn stinger(&mut self, name: &str) {
        self.told.stingers.push(name.into());
    }
    pub fn silence(&mut self) {
        self.told.music = Some(None);
    }

    /// Let the gamepad rumble for so many seconds, from 0 to 1: `step.rumble(0.5, 0.2)`. The two motors and the curve
    /// can be changed in what comes back: `step.rumble(1., 0.6).curve = RumbleCurve::Fade;`
    ///
    /// Players can turn it off, see [`Preferences::rumble`]. Windows and Linux have it, macOS does not.
    pub fn rumble(&mut self, strength: f32, seconds: f64) -> &mut Rumble {
        let at = self.told.rumbles.len();
        self.told.rumbles.push(Rumble { strong: strength, weak: strength, seconds, curve: RumbleCurve::Steady });
        &mut self.told.rumbles[at]
    }

    /// Show a particle effect once at a place, such as `explosion`: a file `assets/effects/<name>.toml`, or one of
    /// the engine. The place is a `Vec3`, or a `Vec2` in a flat world. The entity that comes back goes by itself.
    ///
    /// For an effect that stays, give an entity an [`Emitter`](crate::particles::Emitter). One with `loop`, such as
    /// `fire`, `magic` or `healing`, has no end of its own. Here it plays for 10 s, and `agentengine check` and the log
    /// warn of it: say how long with [`effect_for`](Self::effect_for).
    pub fn effect(&mut self, world: &mut World, name: &str, at: impl Into<Spot>) -> Entity {
        crate::effects::play(world, name, at.into(), self.tick.0)
    }
    /// The same for an effect that has no end: it emits for so many seconds, and fades.
    pub fn effect_for(&mut self, world: &mut World, name: &str, at: impl Into<Spot>, seconds: f64) -> Entity {
        let entity = self.effect(world, name, at);
        if let Some(emitter) = world.get_mut::<agentengine_particles::Emitter>(entity) {
            let until = self.tick.0 + (seconds * Tick::RATE as f64).round() as u64;
            (emitter.until, emitter.remove_at) = (Some(until), Some(until + 600));
        }
        entity
    }

    /// Let the whole world stand still for some ticks from now on, so that a blow is felt: 3 to 6 are usual. Bodies,
    /// walkers, figures and sprites wait, while particles, sounds and the interface go on. A longer pause that runs
    /// already is not made shorter.
    ///
    /// What the game itself does in each step waits only if it asks: `if step.is_frozen(&self.world) { return; }`.
    /// For one figure alone there is [`Animator::pause`](crate::animation::Animator::pause).
    pub fn freeze(&mut self, world: &mut World, ticks: u32) {
        crate::freeze::begin(world, ticks);
    }
    /// Whether the world stands still in this tick, because of [`freeze`](Self::freeze).
    pub fn is_frozen(&self, world: &World) -> bool {
        crate::freeze::left(world) > 0
    }

    /// Nothing moves in this tick, and that is meant: a title is open, or a pause. Without it a scene whose bodies nobody
    /// has moved since the start gets a warning that `step.physics` is missing.
    pub fn waits(&mut self) {
        self.told.ran.waits = true;
    }

    /// Shake the camera: 0.2 for a step of a giant, 1 for an explosion. It adds up to 1 and fades by itself. The place
    /// is where the cause is, a `Vec3`, or a `Vec2` in a flat world: what is far away shakes less. `()` is everywhere.
    ///
    /// It is for the [`Rig`](crate::Rig) or `camera2` that is seen. How far and how long are fields of these.
    pub fn shake(&mut self, world: &mut World, trauma: f32, place: impl Into<Place>) {
        rig::shake(world, trauma, place.into());
    }
    /// Jerk the [`Rig`](crate::Rig) that is seen so many degrees up and to the left, as a shot does. It comes back by
    /// itself.
    pub fn kick(&mut self, world: &mut World, up: f32, left: f32) {
        rig::active_mut(world).into_iter().for_each(|rig| rig.kick(up, left));
    }
    /// Show everything larger for a moment, by a tenth with 0.1, for a hit or a dash. A negative number shows more
    /// around it. To aim, set `zoom` of the [`Rig`](crate::Rig), which stays.
    pub fn punch(&mut self, world: &mut World, larger: f32) {
        rig::active_mut(world).into_iter().for_each(|rig| rig.punch(larger));
    }
    /// See the scene through this camera from now on: it gets the highest `priority`. If both have a
    /// [`Rig`](crate::Rig), the picture moves there in so many seconds. 0 is a cut.
    pub fn camera(&mut self, world: &mut World, camera: Entity, seconds: f32) {
        rig::choose(world, camera, seconds);
    }

    /// Whether a tile with this tag is at a place of a flat world, in any map and layer: `"spikes"`, `"water"`, or what else
    /// the sheet of the tiles calls them.
    ///
    /// ```
    /// # use agentengine_game::prelude::*;
    /// # fn step(world: &World, step: &Step<()>, feet: Vec2) -> bool {
    /// step.is_tagged(world, feet + Vec2::new(0., 0.1), "spikes")
    /// # }
    /// ```
    pub fn is_tagged(&self, world: &World, at: Vec2, tag: &str) -> bool {
        let mut maps = world.all::<agentengine_sprite::Tilemap>().peekable();
        if maps.peek().is_none() {
            return false;
        }
        let art = self.base.library.art();
        maps.any(|(entity, map)| {
            let from = world.get::<agentengine_world::Transform2>(entity).map_or(at, |place| at - place.position);
            map.is_tagged(&art, map.cell_at(from), tag)
        })
    }

    /// The surface of the [`Water`](crate::Water) at a place, with its waves: for what swims, floats or gets wet. Of
    /// several above each other it is the closest one. `None` where there is none.
    ///
    /// ```
    /// # use agentengine_game::prelude::*;
    /// # fn step(world: &World, step: &Step<()>, boat: &mut Vec3) {
    /// if let Some(water) = step.water(world, *boat) {
    ///     boat.y = water.height as f32;
    ///     *boat += water.flow * step.seconds;
    /// }
    /// # }
    /// ```
    pub fn water(&self, world: &World, at: Vec3) -> Option<crate::WaterPoint> {
        crate::water::point(world, at, self.time)
    }

    /// Paint something on what is there, such as `scorch` where a shot has hit: a file `assets/decals/<name>.toml`, or one
    /// of the engine, see `describe assets`. `normal` is that of the wall or the ground, and `size` its width in metres.
    ///
    /// The entity that comes back fades and goes by itself, and the oldest ones go when there are too many. For one that
    /// stays, give an entity a [`Decal`](crate::land::Decal).
    pub fn decal(&mut self, world: &mut World, name: &str, at: Vec3, normal: Vec3, size: f32) -> Entity {
        let look = crate::ground::look(name, &self.base.library).unwrap_or_else(|fault| {
            self.told.faults.push(fault);
            crate::ground::missing()
        });
        agentengine_land::play(world, look, at, normal, size, self.tick.0)
    }
    /// The terrain above or below a place: how high it is there, its normal and what was painted on it. `None` beside
    /// all terrain. Buildings do not count, for them ask the physics.
    pub fn ground(&self, world: &World, at: Vec3) -> Option<crate::land::Standing> {
        self.grounds(world).at(at)
    }
    /// All terrain of the world, for whoever asks for many places at once: `let grounds = step.grounds(&self.world)`, and
    /// then `grounds.at(place)`. A function that takes it writes `agentengine_game::land::Grounds`.
    pub fn grounds(&self, world: &World) -> crate::land::Grounds {
        self.base.library.land().grounds(world, &self.base.library)
    }

    /// Move all figures on by this tick, now and not after the step. Only needed for what depends on it in the same
    /// tick, such as a sword that hangs on a hand.
    pub fn animate(&mut self, world: &mut World) {
        if !self.is_frozen(world) && !std::mem::replace(&mut self.told.animated, true) {
            crate::figures::animate(world, &self.base.library);
        }
    }
    /// What a figure can do by this name, a state of its graph or a clip of its model, or `None` if it has neither. So a
    /// game can play the best that somebody has: `hurt_hard`, else `hurt`. It tells the layer, the length in seconds, the
    /// windows and whether it stays.
    pub fn movement(&self, world: &World, figure: Entity, name: &str) -> Option<crate::animation::Movement> {
        self.base.library.figures_of(world).movement(world.get(figure)?, name)
    }
    /// Where a bone of a figure is in the world, as the last tick has left it: a hand that lets go, a mouth that spits.
    /// `None` without a figure or such a bone. What stays there is better `attached` to it in the scene.
    pub fn bone(&self, world: &World, figure: Entity, bone: &str) -> Option<agentengine_core::Transform3D> {
        self.base.library.figures_of(world).bone(world, figure, bone)
    }

    /// Let one tick pass in space: bodies fall, characters walk, figures with `turns` look where they go, and those
    /// with [`Feet`](crate::animation::Feet) stand on the ground. Call it once in each step, after everything that
    /// pushes or steers.
    ///
    /// It is `physics.step(world)` and what belongs to it: [`Solid`](crate::Solid) entities get the collider of what is
    /// drawn, and colliders with the shape `model` the triangles of the file with that name.
    #[cfg(feature = "physics")]
    pub fn physics(&mut self, world: &mut World, physics: &mut crate::physics::Physics) {
        self.told.ran.physics = true;
        if self.is_frozen(world) {
            return physics.rest();
        }
        crate::ground::settle(world, self.base);
        crate::bodies::fit(world);
        crate::ground::fit(world, &self.base.library);
        crate::bodies::give_models(world, physics, &self.base.library);
        let before = crate::sound::standing(world);
        crate::bodies::step(world, physics, &self.base.library.figures());
        crate::sound::heard(world, physics, &before, (self.tick.0, &self.base.library), &mut self.told.sounds);
        crate::bodies::turn(world, &self.base.library.figures());
        crate::bodies::hold(world);
        if world.first::<agentengine_animation::Feet>().is_some() {
            self.plant_feet(world, physics);
        }
    }
    /// The same in the plane. A `collider2` on a tile map gets the shape of all tiles with the tag `solid`.
    #[cfg(feature = "physics-flat")]
    pub fn physics2(&mut self, world: &mut World, physics: &mut crate::physics::Physics2) {
        self.told.ran.physics2 = true;
        if self.is_frozen(world) {
            return physics.rest();
        }
        crate::bodies::fit2(world, &self.base.library);
        let before = crate::sound::standing2(world);
        physics.step(world);
        crate::sound::heard2(world, physics, &before, (self.tick.0, &self.base.library), &mut self.told.sounds);
    }

    /// Let everybody with a [`Walker`](crate::nav::Walker) go towards its goal, around walls and each other. Call it
    /// once in each step, after goals were set and before [`physics`](Self::physics).
    ///
    /// The ground is made of all colliders that stand still, and again when they change, with each
    /// [`WalkArea`](crate::WalkArea) and [`WalkLink`](crate::WalkLink) of the world. Bodies that move and characters are
    /// in the way. Who has a [`Character`](crate::physics::Character) too walks with it, on slopes and stairs.
    #[cfg(feature = "physics")]
    pub fn navigate(
        &mut self,
        world: &mut World,
        navigation: &mut crate::Navigation,
        physics: &mut crate::physics::Physics,
    ) -> Vec<agentengine_nav::Event> {
        self.told.ran.navigate = true;
        if self.is_frozen(world) {
            return Vec::new();
        }
        if navigation.is_new() {
            crate::bodies::fit(world);
            crate::ground::fit(world, &self.base.library);
            crate::bodies::give_models(world, physics, &self.base.library);
            physics.sync(world);
        }
        self.told.faults.extend(navigation.look(world, physics, self.tick.0));
        crate::walking::prepare(world, crate::walking::feet);
        let passing = crate::walking::passing(world, physics);
        let events = self.walk(world, &navigation.mesh, &passing);
        crate::walking::lead(world);
        events
    }
    /// The same in a flat world seen from above: around the tiles with the tag `solid`, colliders and whatever moves.
    pub fn navigate2(&mut self, world: &mut World, navigation: &mut crate::Navigation2) -> Vec<agentengine_nav::Event> {
        self.told.ran.navigate2 = true;
        if self.is_frozen(world) {
            return Vec::new();
        }
        #[cfg(feature = "physics-flat")]
        crate::bodies::fit2(world, &self.base.library);
        let faults = navigation.look(world, &self.base.library.art(), self.tick.0);
        self.told.faults.extend(faults);
        #[cfg(feature = "physics-flat")]
        crate::walking::prepare(world, |world, entity| world.has::<crate::physics::Character2>(entity).then_some(0.));
        #[cfg(feature = "physics-flat")]
        let passing = crate::walking::passing2(world);
        #[cfg(not(feature = "physics-flat"))]
        let passing = [];
        let events = self.walk(world, &navigation.grid, &passing);
        #[cfg(feature = "physics-flat")]
        crate::walking::lead2(world);
        events
    }
    /// Move the walkers that are on this kind of ground, and tell now and then why somebody does not get to the goal.
    fn walk(
        &mut self,
        world: &mut World,
        ground: &dyn agentengine_nav::Ground,
        passing: &[agentengine_nav::Passing],
    ) -> Vec<agentengine_nav::Event> {
        let flat = ground.is_flat();
        let others: Vec<Entity> = world
            .all::<agentengine_nav::Walker>()
            .map(|(entity, _)| entity)
            .filter(|entity| world.has::<agentengine_world::Transform>(*entity) == flat)
            .collect();
        let only = |entity: Entity, _: &agentengine_nav::Walker| !others.contains(&entity);
        let mut options = agentengine_nav::Options { passing, ..agentengine_nav::Options::default() };
        if !others.is_empty() {
            options.only = Some(&only);
        }
        let events = agentengine_nav::navigate_with(world, ground, self.seconds, &options);
        if self.tick.0.is_multiple_of(60) && !cfg!(feature = "packaged") {
            let mut faults = agentengine_nav::explain(world, ground);
            let names: Vec<String> =
                others.iter().map(|entity| format!("walker `{}`:", world.label(*entity))).collect();
            faults.retain(|fault| !names.iter().any(|name| fault.cause.starts_with(name)));
            self.told.warnings.extend(faults);
        }
        events
    }

    /// Put the feet of all figures with [`Feet`](crate::animation::Feet) on the ground that the physics knows.
    /// [`physics`](Self::physics) does it by itself.
    #[cfg(feature = "physics")]
    pub fn plant_feet(&mut self, world: &mut World, physics: &crate::physics::Physics) {
        self.animate(world);
        let library = self.base.library.figures();
        agentengine_animation::plant_feet_on(world, &library, Tick::DT, |entity, from, depth| {
            let hit = physics.ray(from, Vec3::DOWN, depth as f32, &crate::physics::Filter::all().without(entity))?;
            let moved = physics.velocity_at(hit.entity, hit.point) * Tick::DT;
            Some(agentengine_animation::Floor { point: hit.point, normal: hit.normal, moved })
        });
    }

    /// Tell what happened. Agents read it with `log`. Takes a text, a number or `json!({"hit": 3})`.
    pub fn log(&mut self, what: impl Into<Value>) {
        self.told.log.push(what.into());
    }

    /// Say why something that was asked for does not happen:
    /// `step.refuse("jump", format_args!("cooldown, {left} ticks left"))`. `agentengine trace { press jump; step 30 }` tells
    /// it to whoever wonders why a key does nothing. Nobody else gets it, it is no part of the state, and with
    /// `format_args!` instead of `format!` it costs nothing while nobody asks.
    pub fn refuse(&mut self, what: &str, why: impl Display) {
        if let Some(refused) = &mut self.told.refused {
            refused.push((what.to_owned(), why.to_string()));
        }
    }

    /// A line in space, to see what the code thinks. It stays until the next tick.
    pub fn line(&mut self, from: Vec3, to: Vec3, color: Color) {
        self.told.marks.line(from, to, color);
    }
    /// A text in space, until the next tick.
    pub fn label(&mut self, at: Vec3, text: impl Into<String>, color: Color) {
        self.told.marks.label(at, text, color);
    }

    /// The entity was put somewhere else in this tick. Without this the picture shows it flying there. A camera that
    /// follows it is there at once too.
    pub fn cut(&mut self, entity: Entity) {
        self.told.cuts.push(entity);
    }
    /// The same for all there is at the end of this tick, also for what is spawned later in it: the world is another one
    /// now. An entity of the new one can have the number of an old one, and would come flying from its place.
    pub fn cut_all(&mut self) {
        self.told.cut_all = true;
    }

    /// Keep something for the player that no saved game takes back, such as the levels that are open or the best time:
    /// `step.keep("levels", 3)`. It is written into the folder of the player, and the next game finds it with
    /// [`Start::kept`]. `None` forgets it.
    pub fn keep(&mut self, name: &str, value: impl Reflect) {
        self.told.kept |= self.kept.write(name, value.to_save());
    }
    /// What was kept under this name: `step.kept::<u32>("levels").unwrap_or(1)`. A recording begins with all of it, so
    /// a step may depend on it.
    pub fn kept<T: Reflect>(&mut self, name: &str) -> Option<T> {
        self.kept.read(name).unwrap_or_else(|fault| {
            self.told.faults.push(fault);
            None
        })
    }

    /// Tell of something that went wrong without stopping the game, such as a name in a file that nobody has. The log
    /// and `agentengine` show it, each one once.
    pub fn fault(&mut self, fault: Fault) {
        self.told.faults.push(fault);
    }

    /// Save the state after this tick under a name. The tick only copies the state, some milliseconds for a large game.
    /// The file is written beside the next ticks, and a [`load`](Self::load) waits for it.
    pub fn save(&mut self, name: &str) {
        self.told.asks.push(Ask::Save { name: name.into(), about: Value::Null, picture: false });
    }
    /// The same for a page on which the player chooses a saved game: with whatever the page shall tell about it, and with
    /// a small picture of the scene, which costs about as much as one more picture in the window. [`ui.saved()`](crate::Pages::saved) lists them.
    ///
    /// `step.save_with("1", json!({"level": "The cellar", "played": 754}));`
    pub fn save_with(&mut self, name: &str, about: impl Into<Value>) {
        self.told.asks.push(Ask::Save { name: name.into(), about: about.into(), picture: true });
    }
    /// Remove a saved game after this tick.
    pub fn delete_save(&mut self, name: &str) {
        self.told.asks.push(Ask::Delete(name.into()));
    }
    /// Go on from a saved state after this tick. If there is none, nothing happens. One that is damaged or does not fit
    /// changes nothing either: the log tells it, and [`Saved::fault`](crate::Saved::fault).
    pub fn load(&mut self, name: &str) {
        self.told.asks.push(Ask::Load(name.into()));
    }
    /// End the program after this tick.
    pub fn quit(&mut self) {
        self.told.asks.push(Ask::Quit);
    }
}
