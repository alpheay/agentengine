//! What an entity can say about its sounds.
use agentengine_core::Vec3;
use agentengine_reflect::{Component, Reflect};
use agentengine_world::Entity;
use std::collections::BTreeMap;

/// A sound that goes on as long as its entity is there, at the place of the entity: a fire, a machine, a river.
///
/// Without a place, or with `range = 0`, it is as loud everywhere: music, wind, rain.
/// `sound = { file = "theme.ogg", range = 0, volume = 0.5 }` in a scene file.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "sound")]
pub struct SoundSource {
    /// A file below `assets`, or a sound of the engine without an ending, such as `fire`. `describe assets` has them. As
    /// everywhere, `bark` can also stand for `bark.ogg`, or for `bark-1.ogg`, `bark-2.ogg` and so on.
    pub file: String,
    /// 1 is as it was recorded.
    #[reflect(min = 0, max = 8)]
    pub volume: f32,
    /// 2 is an octave higher.
    #[reflect(min = 0.05, max = 16)]
    pub pitch: f32,
    /// Farther away than this it is not heard, in metres or units of the flat world. 0 is everywhere. Without it 40
    /// metres, or one and a half times the height of a flat picture.
    #[reflect(min = 0)]
    pub range: Option<f32>,
    /// Begin again at the end. Without it the sound is heard once, when the entity appears.
    #[reflect(was = "loop")]
    pub repeat: bool,
    /// Whether it plays.
    pub on: bool,
}

impl Default for SoundSource {
    fn default() -> Self {
        Self { file: String::new(), volume: 1., pitch: 1., range: None, repeat: true, on: true }
    }
}
impl SoundSource {
    pub fn new(file: impl Into<String>) -> Self {
        Self { file: file.into(), ..Self::default() }
    }
    pub(crate) fn plays(&self) -> bool {
        self.on && !self.file.is_empty()
    }
}

/// Sounds for what happens to an entity. `sounds = {}` is enough for a character that walks, jumps and lands, and for a
/// body that hits something.
///
/// Each is a file below `assets` or a sound of the engine. An empty one is silent: `sounds = { jump = "" }`. On ground
/// with a [`Surface`] a step, a jump, a landing and a hit sound like that.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Sounds {
    /// A foot comes down: the event `footstep` of its figure or its sprite sheet. Louder when it runs.
    pub footstep: String,
    /// Its character leaves the ground upwards.
    pub jump: String,
    /// Its character comes down again. The longer it fell, the louder.
    pub land: String,
    /// Its body and something else hit each other. The harder, the louder.
    pub hit: String,
    /// Something comes into its collider, which is a `sensor`.
    pub touch: String,
    /// Other events of its figure or its sprite sheet by their names: `events = { swing = "whoosh" }`.
    pub events: BTreeMap<String, String>,
    /// Of all of them.
    #[reflect(min = 0, max = 8)]
    pub volume: f32,
    /// As in `sound`.
    #[reflect(min = 0)]
    pub range: Option<f32>,
    /// By how much the pitch differs from one time to the next, so that two steps are not the same.
    #[reflect(min = 0, max = 0.9)]
    pub vary: f32,
}

impl Default for Sounds {
    fn default() -> Self {
        Self {
            footstep: "step".into(),
            jump: "jump".into(),
            land: "land".into(),
            hit: "thud".into(),
            touch: String::new(),
            events: BTreeMap::new(),
            volume: 1.,
            range: None,
            vary: 0.08,
        }
    }
}
impl Sounds {
    /// What an event of an animation sounds like.
    pub(crate) fn of(&self, event: &str) -> Option<&str> {
        let own = self.events.get(event);
        let known = || match event {
            "footstep" => Some(&self.footstep),
            "takeoff" => Some(&self.jump),
            "land" => Some(&self.land),
            _ => None,
        };
        own.or_else(known).map(String::as_str)
    }
}

/// What a [`Room`] sounds like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Echo {
    /// Walls and furniture close by.
    #[default]
    SmallRoom,
    Hall,
    /// Rough rock: dark, long and blurred.
    Cave,
    /// Six seconds long.
    Cathedral,
    /// Hardly anything, from trunks all around.
    Forest,
    /// The two rows of houses throw it back and forth.
    Street,
    /// It rings.
    MetalCorridor,
    /// Only low tones, also of the sounds themselves.
    Underwater,
}

/// A place with an echo. Whoever hears from inside of it hears everything in it, and a sound inside of it has the echo
/// also for those who are outside. From one room to the next it changes smoothly.
///
/// ```toml
/// [entities.sky]
/// room = { kind = "forest" }                      # Without a size: the whole scene.
/// [entities.cave]
/// at = [20, 3, 0]
/// room = { size = [18, 6, 26], kind = "cave" }    # The smallest one counts where several are.
/// ```
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Room {
    /// Width, height and depth of the box around the entity, which turns and grows with it. A larger room sounds longer.
    /// In a flat world the depth does not count. Without it the room is the whole scene.
    pub size: Option<Vec3>,
    pub kind: Echo,
    /// How loud the echo is. 0 is a room that swallows it.
    #[reflect(min = 0, max = 4)]
    pub level: f32,
    /// Seconds in which the echo is gone. Without it, what fits the kind and the size.
    #[reflect(min = 0.1, max = 20)]
    pub decay: Option<f32>,
    /// How many metres, or units of a flat world, it takes to come in.
    #[reflect(min = 0)]
    pub edge: f32,
}

impl Default for Room {
    fn default() -> Self {
        Self { size: None, kind: Echo::SmallRoom, level: 1., decay: None, edge: 2. }
    }
}

/// Lets sounds know the place: `hearing = {}` on one entity of the scene, such as the one with the sky, or
/// `settings.hearing = Some(Hearing::default())` for all scenes of a game. It asks the physics, and changes nothing in the
/// state.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Hearing {
    /// What is behind something solid is dull and quieter, less so if there is a door near by. Bodies smaller than a metre
    /// and characters do not count.
    pub walls: bool,
    /// Where no `room` is, the distances to the walls around tell how large the place is, and it sounds like that. The
    /// `surface` of the walls counts too.
    pub measure: bool,
    /// Who hears, for a camera that is not where the player is: the walls and rooms are then those of this entity. One with
    /// a `character` hears at the height of its head, any other exactly at its place.
    pub ear: Option<Entity>,
    /// How many rays it may cost in each picture. What is left over waits for the next one.
    #[reflect(min = 0, max = 10000)]
    pub rays: u32,
}

impl Default for Hearing {
    fn default() -> Self {
        Self { walls: true, measure: true, ear: None, rays: 160 }
    }
}

/// What something is made of, for the sounds of feet and of whatever hits it: `surface = "wood"` on the entity with the
/// collider, or on one above it.
///
/// Who walks there with `sounds` then makes the sound `step-wood` instead of `step`, leaves it with `jump-wood`, lands with
/// `land-wood`, and a body hits it with `thud-wood`, if there is such a sound: a file `step-wood.ogg`, several from
/// `step-wood-1.ogg` on that take turns, or one of the engine, which has steps for `wood`, `stone`, `metal`, `grass`, `sand`, `snow` and `water`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Surface(pub String);

/// How soon one piece of music follows another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Change {
    /// With the next bar of the piece that plays.
    #[default]
    Bar,
    Beat,
    Now,
}

/// The music of the scene, on one entity: `music = { name = "forest", heat = 0.3 }`. It wins over `step.music`.
///
/// The name is a piece with layers, `assets/music/forest.toml`, or a single file. `describe music` shows how a piece is
/// written.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Music {
    /// Empty is silence.
    pub name: String,
    /// From 0, calm, to 1, a fight. It decides which layers are heard, and they fade.
    #[reflect(min = 0, max = 1)]
    pub heat: f32,
    #[reflect(min = 0, max = 4)]
    pub volume: f32,
    pub change: Change,
}

impl Default for Music {
    fn default() -> Self {
        Self { name: String::new(), heat: 0., volume: 1., change: Change::Bar }
    }
}
impl Music {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), ..Self::default() }
    }
}
