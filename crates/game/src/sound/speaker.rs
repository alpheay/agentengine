//! The bridge from what a tick tells to the loudspeaker.
use super::SoundSource;
use super::ear::Ear;
use super::made::{LOOPS, RATE, SOUNDS, make};
use super::now::source;
use crate::game::{Preferences, Sound};
use crate::library::Library;
use agentengine_audio::{Bus, Clip, Controller, Cpal, LoopMode, Mixer, Output, Player, Source, linear_to_db};
use agentengine_core::{Fault, Result};
use agentengine_world::{Entity, World};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

/// Whether there is such a sound, without making it.
pub fn find(name: &str, library: &Library) -> Result<()> {
    let known = || SOUNDS.iter().chain(&LOOPS).map(|(name, _)| *name);
    if known().any(|own| own == name) {
        return Ok(());
    }
    if name.contains('.') {
        return library.sound(name).map(drop);
    }
    Err(Fault::new(format!("there is no sound `{name}`"))
        .fix(format!("{}; a file needs its ending, such as `{name}.wav`", agentengine_reflect::closest(name, known()))))
}

/// A file below `assets`, or a sound of the engine.
fn load(name: &str, library: &Library, looping: bool) -> Result<Clip> {
    let clip = if let Some(samples) = make(name) {
        Clip::generated(RATE, samples.into_iter().map(|s| [s; 2]).collect::<Vec<_>>())?
    } else {
        find(name, library)?;
        let sound = library.sound(name)?;
        let samples = sound.samples()?;
        let channels = sound.channels.max(1) as usize;
        let value = |s: i16| f32::from(s) / 32768.;
        let frames: Vec<[f32; 2]> =
            samples.chunks_exact(channels).map(|f| [value(f[0]), value(f[channels.min(2) - 1])]).collect();
        Clip::generated(sound.rate, frames)?
    };
    let count = clip.frames().len();
    if looping { clip.looping(LoopMode::Forward, 0, count) } else { Ok(clip) }
}

/// The sounds of one round are few. A game that starts hundreds in a tick would only be loud.
const AT_ONCE: usize = 24;
/// As many sounds go on at the same time. The mixer has 256 voices for everything.
const GOING: usize = 96;
const MUSIC: [u32; 2] = [1, 2];
/// The bus of the music. It goes to bus 0, which is everything.
const MUSIC_BUS: usize = 1;
/// Quieter than what happens.
pub const MUSIC_VOLUME: f32 = 0.4;
/// The first number of a sound that goes on. Below are the short ones, each with its own by its name.
const FIRST: u32 = 1 << 20;
/// How long a sound that goes on takes to come and to go, in seconds.
const FADE: f32 = 0.25;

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
    ear: Ear,
    going: Vec<Going>,
    next: u32,
    last: Instant,
    /// What the buses were set to.
    loudness: [f32; 2],
}

/// A sound that goes on.
struct Going {
    entity: Entity,
    id: u32,
    file: String,
    /// From 0 to 1, and then back to 0 before it ends.
    level: f32,
    sound: Sound,
    ends: bool,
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
        Self::with(controller, Device::Opening(open.ok()))
    }
    fn with(controller: Controller, output: Device) -> Self {
        Self {
            controller,
            output,
            clips: HashMap::new(),
            ids: BTreeMap::new(),
            music: None,
            side: 0,
            library: 0,
            ear: Ear::Nowhere,
            going: Vec::new(),
            next: FIRST,
            last: Instant::now(),
            loudness: [1.; 2],
        }
    }

    /// Once per picture, from where that was seen, and as loud as the player wants it.
    pub fn update(&mut self, world: Option<&World>, ear: Ear, wanted: &Preferences, library: &Library) {
        if let Device::Opening(thread) = &mut self.output
            && thread.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(Ok(device)) = thread.take().map(JoinHandle::join)
        {
            self.output = Device::Open(Box::new(device));
        }
        if self.ear != ear {
            self.ear = ear;
            let _ = self.controller.listener(ear.listener());
        }
        for (bus, volume) in wanted.loudness().into_iter().enumerate() {
            let own = Bus { volume_db: linear_to_db(volume), mute: volume == 0., ..Bus::default() };
            // A full queue takes it with the next picture.
            if self.loudness[bus] != volume && self.controller.bus(bus, own).is_ok() {
                self.loudness[bus] = volume;
            }
        }
        let now = Instant::now();
        let seconds = now.duration_since(std::mem::replace(&mut self.last, now)).as_secs_f32();
        self.go_on(world, library, seconds);
        if let Device::Open(device) = &mut self.output {
            device.advance(0);
        }
        self.controller.collect();
    }

    /// Files that have changed are read again.
    fn refresh(&mut self, library: &Library) {
        if self.library != library.version() {
            self.library = library.version();
            self.clips.clear();
        }
    }

    pub fn play(&mut self, sounds: Vec<Sound>, library: &Library) {
        self.refresh(library);
        for sound in sounds.into_iter().take(AT_ONCE) {
            // A missing file was told by the session.
            let clip = self.clips.entry(sound.name.clone()).or_insert_with(|| load(&sound.name, library, false).ok());
            let Some(clip) = clip.clone() else { continue };
            // The first ones belong to the music.
            let next = self.ids.len() as u32 + 8;
            let id = *self.ids.entry(sound.name.clone()).or_insert(next);
            // A full queue loses a sound, which nobody misses among so many.
            let _ = self.controller.play(Player { polyphony: 8, ..player(id, &sound, 1., &self.ear) }, clip);
        }
    }

    /// The sounds that go on: begin the new ones, let the others follow their entities, and end those that are gone.
    fn go_on(&mut self, world: Option<&World>, library: &Library, seconds: f32) {
        let is_there = |world: &World| world.first::<SoundSource>().is_some();
        if self.going.is_empty() && !world.is_some_and(is_there) {
            return;
        }
        self.refresh(library);
        let mut wanted: BTreeMap<Entity, Sound> = BTreeMap::new();
        if let Some(world) = world {
            for (entity, own) in world.all::<SoundSource>().filter(|(_, own)| own.repeat && own.plays()) {
                wanted.insert(entity, source(world, entity, own));
            }
        }
        for one in &mut self.going {
            match wanted.get(&one.entity).filter(|sound| sound.name == one.file && !one.ends) {
                Some(sound) => {
                    let new = one.level < 1. || *sound != one.sound;
                    one.level = (one.level + seconds / FADE).min(1.);
                    if new {
                        one.sound = sound.clone();
                        let _ = self.controller.update(player(one.id, &one.sound, one.level, &self.ear));
                    }
                    wanted.remove(&one.entity);
                }
                None => {
                    one.ends = true;
                    one.level -= seconds / FADE;
                    let _ = if one.level > 0. {
                        self.controller.update(player(one.id, &one.sound, one.level, &self.ear))
                    } else {
                        self.controller.stop(one.id)
                    };
                }
            }
        }
        self.going.retain(|one| !one.ends || one.level > 0.);
        for (entity, sound) in wanted {
            // Nobody hears one that is too far away. It begins when somebody comes near.
            if self.going.len() >= GOING || (self.ear.hears(&sound).loud <= 0. && sound.volume > 0.) {
                continue;
            }
            let id = self.next;
            let Some(source) = going(&sound.name, library, &mut self.clips) else { continue };
            // Quiet at first, so that the beginning of a level is no bang.
            if self.controller.play(player(id, &sound, 0., &self.ear), source).is_ok() {
                self.next = FIRST + (self.next + 1 - FIRST) % (u32::MAX - FIRST);
                self.going.push(Going { entity, id, file: sound.name.clone(), level: 0., sound, ends: false });
            }
        }
    }

    pub fn music(&mut self, wanted: Option<String>, library: &Library) {
        if self.music == wanted {
            return;
        }
        let _ = self.controller.stop(MUSIC[self.side]);
        self.music.clone_from(&wanted);
        let Some(file) = wanted else { return };
        self.refresh(library);
        self.side = 1 - self.side;
        let player =
            Player { id: MUSIC[self.side], volume_db: linear_to_db(MUSIC_VOLUME), bus: MUSIC_BUS, ..Player::default() };
        if let Some(source) = going(&file, library, &mut self.clips) {
            let _ = self.controller.play(player, source);
        }
    }
}

fn player(id: u32, sound: &Sound, level: f32, ear: &Ear) -> Player {
    Player {
        id,
        volume_db: linear_to_db(sound.volume.clamp(0., 8.) * level),
        pitch: sound.pitch.clamp(0.05, 16.),
        spatial: ear.spatial(sound),
        ..Player::default()
    }
}

/// Something without an end.
fn going(file: &str, library: &Library, clips: &mut HashMap<String, Option<Clip>>) -> Option<Source> {
    if file.ends_with(".ogg") {
        // Decoded while it plays.
        let bytes: Arc<[u8]> = library.sound(file).ok()?.data().into();
        return Source::ogg(bytes, true, 0.).ok();
    }
    // Under another name than the short one of the same file.
    let clip = clips.entry(format!("{file} goes on")).or_insert_with(|| load(file, library, true).ok());
    clip.clone().map(Source::from)
}

#[test]
fn a_misspelt_sound_is_told_with_the_right_one() {
    let library = Library::new(std::env::temp_dir().join("no such folder"));
    assert!(load("expolsion", &library, false).err().unwrap().fix.contains("`explosion`"));
    assert!(load("frie", &library, false).err().unwrap().fix.contains("`fire`"));
}

#[test]
fn a_sound_that_goes_on_follows_its_entity() {
    use agentengine_audio::Offline;
    use agentengine_core::{Transform3D, Vec3};
    use agentengine_world::Transform;
    let library = Library::new(std::env::temp_dir().join("no such folder"));
    let (controller, mixer) = Mixer::new(RATE);
    let mut room = Offline::new(mixer);
    let mut speaker = Speaker::with(controller, Device::Opening(None));
    let mut world = World::new();
    let fire = world.spawn("fire");
    world.with(fire, SoundSource::new("fire")).with(fire, Transform::at(Vec3::new(6., 0., 0.)));
    let ear = Ear::Space(Transform3D::IDENTITY);
    // What comes out of the two sides in the next half second.
    let mut listen = |speaker: &mut Speaker, world: &World| {
        speaker.ear = ear;
        let _ = speaker.controller.listener(ear.listener());
        for _ in 0..30 {
            speaker.go_on(Some(world), &library, 1. / 60.);
            room.advance(RATE as usize / 60);
        }
        let heard = std::mem::take(&mut room.frames);
        let late = &heard[heard.len() / 2..];
        let side = |i: usize| (late.iter().map(|f| f[i] * f[i]).sum::<f32>() / late.len() as f32).sqrt();
        [side(0), side(1)]
    };
    let [left, right] = listen(&mut speaker, &world);
    assert!(right > 0.02 && right > left * 1.5, "{left} {right}");
    world.get_mut::<Transform>(fire).unwrap().position.x = -6.;
    let [left, right] = listen(&mut speaker, &world);
    assert!(left > 0.02 && left > right * 1.5, "{left} {right}");
    // So far away that it is not even played.
    world.get_mut::<Transform>(fire).unwrap().position.x = 60.;
    assert_eq!(listen(&mut speaker, &world), [0.; 2]);
    world.get_mut::<Transform>(fire).unwrap().position.x = 2.;
    assert!(listen(&mut speaker, &world)[1] > 0.02);
    world.despawn(fire);
    listen(&mut speaker, &world);
    assert_eq!((listen(&mut speaker, &world), speaker.going.len()), ([0.; 2], 0));
}
