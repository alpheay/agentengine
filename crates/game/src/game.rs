//! What a game is, and what it gets to work with.
use crate::controls::{Bindings, Controls};
use crate::frame::{Frame, Marks};
use agentengine_core::{Color, Fault, Reload, Result, Tick, Vec3};
use agentengine_reflect::{Reflect, Value};
use agentengine_world::{Entity, Random, Types, World};
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

    /// The names that `start.scene` can have. Agents can jump to them while the game runs.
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

    /// Turn what the player does into commands. Called once before every tick. Nothing can be changed here,
    /// so that a recording holds everything.
    fn controls(&self, _input: &Controls, _send: &mut Vec<Self::Command>) {}

    /// Whatever is not an entity: score, menus, the camera that follows.
    fn draw(&self, _frame: &mut Frame) {}

    /// What the pointer does in the window.
    fn mouse(&self) -> Mouse {
        Mouse::Visible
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
        };
        G::settings(&mut settings);
        settings
    }
}

/// Everything that a first state may depend on.
pub struct Start {
    pub seed: u64,
    /// From `--scene`, or from an agent. One of [`Game::scenes`].
    pub scene: Option<String>,
    /// Made from the seed. Keep it in the state.
    pub random: Random,
    pub(crate) types: Arc<Types>,
    pub(crate) root: PathBuf,
}

impl Start {
    /// An empty world that knows all components by name. `World::new` does not.
    pub fn world(&self) -> World {
        World::with_types((*self.types).clone())
    }
    /// The folder of the game.
    pub fn folder(&self) -> &Path {
        &self.root
    }
    /// A text file in the folder of the game, for a level or a dialogue.
    pub fn read(&self, path: &str) -> Result<String> {
        std::fs::read_to_string(self.root.join(path)).map_err(|e| {
            Fault::from(e).at(path, 0).fix(format!("put the file into {}, or start with --root", self.root.display()))
        })
    }
}

/// Where a sound comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Place {
    /// As loud everywhere, for menus and flat games.
    #[default]
    Everywhere,
    At(Vec3),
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
}

/// What the program around the state is asked to do after a tick.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ask {
    Save(String),
    Load(String),
    Quit,
}

/// What a tick tells the outside. It is not part of the state, so a recording does not repeat it.
#[derive(Clone, Default)]
pub(crate) struct Told {
    pub sounds: Vec<Sound>,
    /// `Some(None)` stops the music.
    pub music: Option<Option<String>>,
    pub log: Vec<Value>,
    pub marks: Marks,
    pub cuts: Vec<Entity>,
    pub asks: Vec<Ask>,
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
    pub(crate) told: &'a mut Told,
    pub(crate) types: &'a Arc<Types>,
    pub(crate) root: fn() -> PathBuf,
}

impl<C> Step<'_, C> {
    /// To begin again: `*self = Self::new(&mut step.start(self.random.bits(), None))?`. The ticks go on counting.
    pub fn start(&self, seed: u64, scene: Option<&str>) -> Start {
        Start {
            seed,
            scene: scene.map(str::to_owned),
            random: Random::new(seed),
            types: self.types.clone(),
            root: (self.root)(),
        }
    }

    /// Play a sound: a file below `assets` such as `hit.wav`, or without an ending one that the engine makes,
    /// such as `hit`, `jump` or `coin`. The place is a point, or `()` for everywhere.
    ///
    /// Change the sound that comes back to vary it: `step.sound("hit", at).pitch = 1.2;`
    pub fn sound(&mut self, name: &str, place: impl Into<Place>) -> &mut Sound {
        let at = self.told.sounds.len();
        self.told.sounds.push(Sound { name: name.into(), place: place.into(), volume: 1., pitch: 1. });
        &mut self.told.sounds[at]
    }
    /// Loop this file until other music or [`silence`](Self::silence). Naming the one that plays changes nothing.
    pub fn music(&mut self, file: &str) {
        self.told.music = Some(Some(file.into()));
    }
    pub fn silence(&mut self) {
        self.told.music = Some(None);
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
