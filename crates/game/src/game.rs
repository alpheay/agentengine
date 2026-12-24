//! What a game is, and what it gets to work with.
use crate::base::{Base, shown};
use crate::controls::{Bindings, Controls};
use crate::frame::{Frame, Marks};
use crate::tuning::Tuning;
use crate::view::View;
use agentengine_core::{Color, Fault, Reload, Result, Tick, Vec2, Vec3};
use agentengine_reflect::{Reflect, Value, closest};
use agentengine_scene::{Changes, Scenes};
use agentengine_sprite::AnimationEvent;
use agentengine_ui::{Theme, Ui};
use agentengine_world::{Entity, Random, Types, World};
use std::path::Path;

/// A game: its state, what may be asked of it, and how it is shown.
///
/// Only [`new`](Self::new) and [`step`](Self::step) are needed. The type itself is the whole state, so whatever
/// influences a later tick is one of its fields.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a game",
    label = "needs `Game`",
    note = "write `impl Game for {Self}` with `NAME`, `Command`, `new` and `step`"
)]
pub trait Game: Reflect + Sized + 'static {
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
    /// game runs.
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

    /// What the pointer does in the window.
    fn mouse(&self) -> Mouse {
        Mouse::Visible
    }

    /// How loud and how large the player wants it, from the page with the settings. Keep the numbers in the state.
    fn preferences(&self) -> Preferences {
        Preferences::default()
    }

    /// Which way the player looks, if the mouse turns that. [`Frame::view`] is this one at the moment of a picture.
    fn view(&self) -> Option<View> {
        None
    }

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

/// What a page with settings offers. See [`Game::preferences`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preferences {
    /// Of everything, with the clicks of the interface. 0 is silent, 1 as it was made.
    pub volume: f32,
    /// Of the music alone, on top of `volume`.
    pub music: f32,
    /// The size of all widgets, from 0.5 to 3: 1.25 is a quarter larger than usual. `Ui::size` then tells less room.
    pub interface: f32,
}
impl Preferences {
    /// Of everything and of the music, as the loudspeaker takes them.
    pub(crate) fn loudness(&self) -> [f32; 2] {
        [self.volume, self.music].map(|volume| if volume.is_finite() { volume.clamp(0., 8.) } else { 1. })
    }
}
impl Default for Preferences {
    fn default() -> Self {
        Self { volume: 1., music: 1., interface: 1. }
    }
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
    /// `false` keeps shadows, glow and edges simple, for a slow computer.
    pub fine: bool,
    /// Stand still while the player looks at another window.
    pub pauses: bool,
    /// Colors and sizes of the interface: `Some(&THEME)` with
    /// `static THEME: Tuning<Theme> = Tuning::new("theme.toml", include_str!("../theme.toml"));`
    pub theme: Option<&'static Tuning<Theme>>,
    /// The quiet clicks of buttons and menus.
    pub ui_sounds: bool,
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
            pauses: false,
            theme: None,
            ui_sounds: true,
        };
        G::settings(&mut settings);
        settings.tables.extend(settings.theme.map(|theme| theme as &dyn Reload));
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
}

impl Start {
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
}
impl Sound {
    pub fn new(name: impl Into<String>, place: impl Into<Place>) -> Self {
        Self { name: name.into(), place: place.into(), volume: 1., pitch: 1., range: None, by: None }
    }
}

/// What the program around the state is asked to do after a tick.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ask {
    Save(String),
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
}
impl Ran {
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
    }
}

/// What a tick tells the outside. It is not part of the state, so a recording does not repeat it.
#[derive(Clone, Default)]
pub(crate) struct Told {
    pub sounds: Vec<Sound>,
    /// `Some(None)` stops the music.
    pub music: Option<Option<String>>,
    pub log: Vec<Value>,
    pub marks: Marks,
    /// The figures have moved in this tick already.
    pub animated: bool,
    pub cuts: Vec<Entity>,
    pub asks: Vec<Ask>,
    pub faults: Vec<Fault>,
    /// What may be wrong.
    pub warnings: Vec<Fault>,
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
}

impl<C> Step<'_, C> {
    /// To begin again: `*self = Self::new(&mut step.start(self.random.bits(), None))?`. The ticks go on counting.
    pub fn start(&self, seed: u64, scene: Option<&str>) -> Start {
        Start { seed, scene: scene.map(str::to_owned), random: Random::new(seed), base: self.base.clone() }
    }

    /// Make an entity from `assets/prefabs/<prefab>.toml`, for example
    /// `step.spawn(&mut self.world, "bullet", "", at)`.
    ///
    /// The name can be empty. `changes` is what is different in this one: `()`, a place as `Vec3`, `Vec2` or
    /// `Transform`, or `json!({"health": {"now": 5}})`. After a mistake nothing is made, and the log tells why.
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
    /// Loop this file until other music or [`silence`](Self::silence). Naming the one that plays changes nothing.
    ///
    /// Music of a scene needs no code: `[entities.music]` with `sound = { file = "theme.ogg", range = 0 }`.
    pub fn music(&mut self, file: &str) {
        self.told.music = Some(Some(file.into()));
    }
    pub fn silence(&mut self) {
        self.told.music = Some(None);
    }

    /// Show a particle effect once at a place, such as `explosion`: a file `assets/effects/<name>.toml`, or one of
    /// the engine. The place is a `Vec3`, or a `Vec2` in a flat world. The entity that comes back goes by itself.
    ///
    /// For an effect that stays, give an entity an [`Emitter`](crate::particles::Emitter).
    pub fn effect(&mut self, world: &mut World, name: &str, at: impl Into<Spot>) -> Entity {
        crate::effects::play(world, name, at.into(), self.tick.0)
    }

    /// Move all figures on by this tick, now and not after the step. Only needed for what depends on it in the same
    /// tick, such as a sword that hangs on a hand.
    pub fn animate(&mut self, world: &mut World) {
        if !std::mem::replace(&mut self.told.animated, true) {
            crate::figures::animate(world, &self.base.library);
        }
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
        crate::bodies::fit(world);
        crate::bodies::give_models(world, physics, &self.base.library);
        let before = crate::sound::standing(world);
        physics.step(world);
        crate::sound::heard(world, physics, &before, self.tick.0, &mut self.told.sounds);
        crate::bodies::turn(world);
        crate::bodies::hold(world);
        if world.first::<agentengine_animation::Feet>().is_some() {
            self.plant_feet(world, physics);
        }
    }
    /// The same in the plane. A `collider2` on a tile map gets the shape of all tiles with the tag `solid`.
    #[cfg(feature = "physics-flat")]
    pub fn physics2(&mut self, world: &mut World, physics: &mut crate::physics::Physics2) {
        self.told.ran.physics2 = true;
        crate::bodies::fit2(world, &self.base.library);
        let before = crate::sound::standing2(world);
        physics.step(world);
        crate::sound::heard2(world, physics, &before, self.tick.0, &mut self.told.sounds);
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
        if navigation.is_new() {
            crate::bodies::fit(world);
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
        agentengine_animation::plant_feet(world, &library, Tick::DT, |entity, from, depth| {
            let hit = physics.ray(from, Vec3::DOWN, depth as f32, &crate::physics::Filter::all().without(entity))?;
            Some((hit.point, hit.normal))
        });
    }

    /// Tell what happened. Agents read it with `log`. Takes a text, a number or `json!({"hit": 3})`.
    pub fn log(&mut self, what: impl Into<Value>) {
        self.told.log.push(what.into());
    }

    /// A line in space, to see what the code thinks. It stays until the next tick.
    pub fn line(&mut self, from: Vec3, to: Vec3, color: Color) {
        self.told.marks.line(from, to, color);
    }
    /// A text in space, until the next tick.
    pub fn label(&mut self, at: Vec3, text: impl Into<String>, color: Color) {
        self.told.marks.label(at, text, color);
    }

    /// The entity was put somewhere else in this tick. Without this the picture shows it flying there.
    pub fn cut(&mut self, entity: Entity) {
        self.told.cuts.push(entity);
    }

    /// Save the state after this tick under a name.
    pub fn save(&mut self, name: &str) {
        self.told.asks.push(Ask::Save(name.into()));
    }
    /// Go on from a saved state after this tick. If there is none, nothing happens.
    pub fn load(&mut self, name: &str) {
        self.told.asks.push(Ask::Load(name.into()));
    }
    /// End the program after this tick.
    pub fn quit(&mut self) {
        self.told.asks.push(Ask::Quit);
    }
}
