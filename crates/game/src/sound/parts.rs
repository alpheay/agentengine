//! What an entity can say about its sounds.
use agentengine_reflect::{Component, Reflect};
use std::collections::BTreeMap;

/// A sound that goes on as long as its entity is there, at the place of the entity: a fire, a machine, a river.
///
/// Without a place, or with `range = 0`, it is as loud everywhere: music, wind, rain.
/// `sound = { file = "theme.ogg", range = 0, volume = 0.5 }` in a scene file.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "sound")]
pub struct SoundSource {
    /// A file below `assets`, or a sound of the engine without an ending, such as `fire`. `describe assets` has them.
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
/// Each is a file below `assets` or a sound of the engine. An empty one is silent: `sounds = { jump = "" }`.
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
