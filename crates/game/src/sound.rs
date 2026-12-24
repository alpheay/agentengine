//! The sounds that a game has without a file, and the bridge from what a tick tells to the loudspeaker.
use crate::game::{Place, Preferences, Sound};
use crate::library::Library;
use crate::view::Eye;
use agentengine_audio::{
    Bus, Clip, Controller, Cpal, Listener, LoopMode, Mixer, Output, Player, Source, Spatial, linear_to_db,
};
use agentengine_core::{Fault, Result};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;
use std::sync::Arc;
use std::thread::JoinHandle;

/// The names of the sounds that the engine makes, for `step.sound("hit", at)`.
pub const SOUNDS: [(&str, &str); 14] = [
    ("click", "a button"),
    ("blip", "a cursor in a menu, a letter of a dialogue"),
    ("step", "a foot on the ground"),
    ("jump", "up"),
    ("land", "down again"),
    ("hit", "a ball on a bat, a sword on a shield"),
    ("hurt", "somebody was hit"),
    ("shoot", "a small weapon"),
    ("explosion", "something large is gone"),
    ("coin", "something was picked up"),
    ("power", "stronger than before"),
    ("whoosh", "something fast went by"),
    ("win", "a round or a level"),
    ("lose", "the last life"),
];

const RATE: u32 = 48_000;

/// Noise and filters with a memory, for one sound.
struct Voice {
    noise: u32,
    low: f64,
    phase: f64,
}

impl Voice {
    /// From -1 to 1.
    fn noise(&mut self) -> f64 {
        // xorshift
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        f64::from(self.noise) / f64::from(u32::MAX) * 2. - 1.
    }
    /// Only what is slower than `hz`.
    fn low(&mut self, value: f64, hz: f64) -> f64 {
        self.low += (value - self.low) * (1. - (-TAU * hz / f64::from(RATE)).exp());
        self.low
    }
    /// A tone whose pitch can change all the time. 0 is a sine, 1 almost a square.
    fn tone(&mut self, hz: f64, edge: f64) -> f64 {
        self.phase = (self.phase + hz / f64::from(RATE)).fract();
        let wave = (self.phase * TAU).sin();
        if edge > 0. { (wave * (1. + edge * 6.)).tanh() } else { wave }
    }
}

/// Fades within about this many seconds.
fn fade(t: f64, seconds: f64) -> f64 {
    (-t / seconds).exp()
}

fn make(name: &str) -> Option<Vec<f32>> {
    // How long, how loud, and one sample after the other.
    type Sample = fn(&mut Voice, f64) -> f64;
    /// Which note of a melody it is, and for how long.
    fn note(t: f64, notes: &[f64], each: f64) -> (f64, f64) {
        let i = ((t / each) as usize).min(notes.len() - 1);
        (notes[i], t - i as f64 * each)
    }
    let (seconds, loud, sample): (f64, f64, Sample) = match name {
        "click" => (0.06, 0.5, |v, t| v.tone(1900. - 9000. * t, 0.) * fade(t, 0.008)),
        "blip" => (0.09, 0.32, |v, t| v.tone(880., 0.4) * fade(t, 0.025)),
        "step" => (0.12, 0.55, |v, t| {
            let noise = v.noise();
            v.low(noise, 900. * fade(t, 0.03) + 120.) * fade(t, 0.028) * 2.2
        }),
        "jump" => (0.22, 0.38, |v, t| v.tone(260. + 1700. * t, 0.35) * fade(t, 0.08)),
        "land" => (0.2, 0.7, |v, t| {
            let noise = v.noise();
            v.low(noise, 500.) * fade(t, 0.03) + v.tone(110. * fade(t, 0.12) + 40., 0.) * fade(t, 0.05)
        }),
        "hit" => (0.18, 0.62, |v, t| {
            let noise = v.noise();
            v.low(noise, 5000.) * fade(t, 0.012) * 0.8 + v.tone(420. * fade(t, 0.05) + 140., 0.2) * fade(t, 0.045)
        }),
        "hurt" => (0.3, 0.42, |v, t| v.tone(420. * fade(t, 0.18) + 60., 0.8) * fade(t, 0.09)),
        "shoot" => (0.22, 0.4, |v, t| {
            let noise = v.noise();
            v.low(noise, 7000.) * fade(t, 0.02) * 0.6 + v.tone(1500. * fade(t, 0.045) + 120., 0.5) * fade(t, 0.06)
        }),
        "explosion" => (1.3, 0.95, |v, t| {
            let noise = v.noise();
            let rumble = v.low(noise, 2600. * fade(t, 0.14) + 90.) * 3. * fade(t, 0.32);
            (rumble + v.tone(70. * fade(t, 0.3) + 28., 0.) * fade(t, 0.3)).tanh()
        }),
        "coin" => (0.42, 0.3, |v, t| {
            let (hz, since) = note(t, &[987.8, 1318.5], 0.075);
            v.tone(hz, 0.3) * fade(since, if t < 0.075 { 0.2 } else { 0.12 })
        }),
        "power" => (0.55, 0.32, |v, t| {
            let (hz, since) = note(t, &[392., 523.3, 659.3, 784., 1046.5], 0.07);
            v.tone(hz, 0.4) * fade(since, 0.13)
        }),
        "whoosh" => (0.4, 0.5, |v, t| {
            let noise = v.noise();
            let swell = (t / 0.4 * TAU * 0.5).sin().max(0.);
            v.low(noise, 300. + 2600. * swell) * swell * swell * 1.6
        }),
        "win" => (1.2, 0.32, |v, t| {
            let (hz, since) = note(t, &[523.3, 659.3, 784., 1046.5], 0.13);
            v.tone(hz, 0.3) * fade(since, if t < 0.39 { 0.15 } else { 0.3 })
        }),
        "lose" => (1.1, 0.34, |v, t| {
            let (hz, since) = note(t, &[392., 349.2, 311.1, 261.6], 0.2);
            v.tone(hz * (1. - 0.03 * since), 0.4) * fade(since, if t < 0.6 { 0.2 } else { 0.25 })
        }),
        _ => return None,
    };
    let mut voice = Voice { noise: 0x9e37_79b9, low: 0., phase: 0. };
    let count = (seconds * f64::from(RATE)) as usize;
    Some(
        (0..count)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                // Neither end may click.
                let ends = (t / 0.001).min(1.) * ((seconds - t) / 0.01).min(1.);
                (sample(&mut voice, t) * loud * ends).clamp(-1., 1.) as f32
            })
            .collect(),
    )
}

/// A file below `assets`, or one of [`SOUNDS`].
fn load(name: &str, library: &Library, looping: bool) -> Result<Clip> {
    if let Some(samples) = make(name) {
        return Clip::generated(RATE, samples.into_iter().map(|s| [s; 2]).collect::<Vec<_>>());
    }
    if !name.contains('.') {
        let known = SOUNDS.iter().map(|(name, _)| *name);
        return Err(Fault::new(format!("there is no sound `{name}`")).fix(format!(
            "{}; a file needs its ending, such as `{name}.wav`",
            agentengine_reflect::closest(name, known)
        )));
    }
    let sound = library.sound(name)?;
    let samples = sound.samples()?;
    let channels = sound.channels.max(1) as usize;
    let value = |s: i16| f32::from(s) / 32768.;
    let frames: Vec<[f32; 2]> =
        samples.chunks_exact(channels).map(|f| [value(f[0]), value(f[channels.min(2) - 1])]).collect();
    let count = frames.len();
    let clip = Clip::generated(sound.rate, frames)?;
    if looping { clip.looping(LoopMode::Forward, 0, count) } else { Ok(clip) }
}

/// The sounds of one round are few. A game that starts hundreds in a tick would only be loud.
const AT_ONCE: usize = 24;
const MUSIC: [u32; 2] = [1, 2];
/// The bus of the music. It goes to bus 0, which is everything.
const MUSIC_BUS: usize = 1;

/// Plays what the ticks tell.
pub struct Speaker {
    controller: Controller,
    output: Device,
    clips: HashMap<String, Option<Clip>>,
    ids: BTreeMap<String, u32>,
    music: Option<String>,
    /// Which of the two players has the music.
    side: usize,
    library: u32,
    /// What the buses were set to.
    loudness: [f32; 2],
}

/// Opening the device can take a tenth of a second, so it happens beside the first pictures.
enum Device {
    Opening(Option<JoinHandle<Cpal>>),
    Open(Box<Cpal>),
}

impl Speaker {
    pub fn new() -> Self {
        let (controller, mixer) = Mixer::new(RATE);
        let open = std::thread::Builder::new().name("audio".into()).spawn(move || Cpal::new(mixer));
        Self {
            controller,
            output: Device::Opening(open.ok()),
            clips: HashMap::new(),
            ids: BTreeMap::new(),
            music: None,
            side: 0,
            library: 0,
            loudness: [1.; 2],
        }
    }

    /// As loud as the player wants it.
    pub fn prefer(&mut self, wanted: &Preferences) {
        for (bus, volume) in [wanted.volume, wanted.music].into_iter().enumerate() {
            let volume = if volume.is_finite() { volume.clamp(0., 8.) } else { 1. };
            let own = Bus { volume_db: linear_to_db(volume), mute: volume == 0., ..Bus::default() };
            // A full queue takes it with the next picture.
            if self.loudness[bus] != volume && self.controller.bus(bus, own).is_ok() {
                self.loudness[bus] = volume;
            }
        }
    }

    /// Once per picture.
    pub fn update(&mut self, eye: Option<&Eye>) {
        if let Device::Opening(thread) = &mut self.output
            && thread.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(Ok(device)) = thread.take().map(JoinHandle::join)
        {
            self.output = Device::Open(Box::new(device));
        }
        if let Some(eye) = eye {
            let place = eye.place.orthonormalized();
            let _ = self.controller.listener(Listener { position: place.origin, basis: place.basis });
        }
        if let Device::Open(device) = &mut self.output {
            device.advance(0);
        }
        self.controller.collect();
    }

    pub fn play(&mut self, sounds: Vec<Sound>, library: &Library) {
        if self.library != library.version() {
            self.library = library.version();
            self.clips.clear();
        }
        for sound in sounds.into_iter().take(AT_ONCE) {
            let clip = self
                .clips
                .entry(sound.name.clone())
                .or_insert_with(|| load(&sound.name, library, false).map_err(|fault| library.fault(fault)).ok());
            let Some(clip) = clip.clone() else { continue };
            // The first ones belong to the music.
            let next = self.ids.len() as u32 + 8;
            let id = *self.ids.entry(sound.name).or_insert(next);
            let spatial = match sound.place {
                Place::Everywhere => None,
                Place::At(position) => Some(Spatial { position, unit_size: 6., ..Spatial::default() }),
            };
            let player = Player {
                id,
                polyphony: 8,
                volume_db: linear_to_db(sound.volume.clamp(0., 8.)),
                pitch: sound.pitch.clamp(0.05, 16.),
                spatial,
                ..Player::default()
            };
            // A full queue loses a sound, which nobody misses among so many.
            let _ = self.controller.play(player, clip);
        }
    }

    pub fn music(&mut self, wanted: Option<String>, library: &Library) {
        if self.music == wanted {
            return;
        }
        let _ = self.controller.stop(MUSIC[self.side]);
        self.music.clone_from(&wanted);
        let Some(file) = wanted else { return };
        self.side = 1 - self.side;
        let source = music(&file, library);
        let player = Player { id: MUSIC[self.side], volume_db: -8., bus: MUSIC_BUS, ..Player::default() };
        if let Err(fault) = source.and_then(|source| self.controller.play(player, source)) {
            library.fault(fault);
        }
    }
}

fn music(file: &str, library: &Library) -> Result<Source> {
    if file.ends_with(".ogg") {
        // Decoded while it plays.
        let bytes: Arc<[u8]> = library.sound(file)?.data().into();
        return Source::ogg(bytes, true, 0.);
    }
    load(file, library, true).map(Source::from)
}

#[test]
fn every_sound_is_heard_and_does_not_click() {
    for (name, _) in SOUNDS {
        let samples = make(name).unwrap();
        let peak = samples.iter().fold(0f32, |a, b| a.max(b.abs()));
        let end = samples.last().unwrap().abs();
        assert!((0.15..1.).contains(&peak) && samples[0].abs() < 0.05 && end < 0.02, "{name}: {peak} {end}");
    }
    assert!(make("expolsion").is_none());
    let library = Library::new(std::env::temp_dir().join("no such folder"));
    assert!(load("expolsion", &library, false).err().unwrap().fix.contains("`explosion`"));
}
