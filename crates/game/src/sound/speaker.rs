//! The bridge from what a tick tells to the loudspeaker.
use super::SoundSource;
use super::ear::Ear;
use super::made::{RATE, make};
use super::names::{find, is_own, lasting};
use super::now::{Cue, source};
use super::parts::Change;
use super::score::{Piece, Score, Tune, VOLUME};
use super::space::{Answer, Around, Box3, Measured, Whose};
use crate::game::{Place, Sound};
use crate::library::Library;
use crate::player::Preferences;
use agentengine_audio::{
    Air, Bus, Clip, Controller, Cpal, Duck, LoopMode, Mixer, Moment, Output, Playback, Player, ROOMS, Reverb, Source,
    linear_to_db,
};
use agentengine_core::{Result, Vec3};
use agentengine_world::{Entity, World};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::thread::JoinHandle;
use std::time::Instant;

/// A file below `assets`, or a sound of the engine.
fn load(name: &str, library: &Library, looping: bool) -> Result<Clip> {
    let own = if is_own(name, library) { make(name) } else { None };
    let clip = if let Some(samples) = own {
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
/// The buses. All go to bus 0, which is everything. A sound is in one of its own only if the music has to know how loud
/// they are, or the player wants them at another volume.
const MUSIC_BUS: usize = 1;
const SOUND_BUS: usize = 2;
const SPEECH_BUS: usize = 3;
/// The first number of a sound that goes on. Below are the short ones, each with its own by its name.
const FIRST: u32 = 1 << 20;
/// The first number of the music. Each piece takes one for each layer.
const FIRST_LAYER: u32 = 1 << 30;
/// How long a sound that goes on takes to come and to go, in seconds.
const FADE: f32 = 0.25;
/// Nobody hears whether something this quiet is behind a wall.
const QUIET: f64 = 0.01;
/// Seconds in which a sound comes out from behind a wall, and in which one room follows another.
const OPENS: f32 = 0.09;
const ENTERS: f32 = 0.2;

/// Plays what the ticks tell.
pub struct Speaker {
    controller: Controller,
    output: Device,
    clips: HashMap<String, Option<Clip>>,
    ids: BTreeMap<String, u32>,
    band: Band,
    library: u32,
    ear: Ear,
    going: Vec<Going>,
    /// The short ones, as long as walls and rooms matter to them.
    short: Vec<(Playback, Place, Way)>,
    space: Space,
    next: u32,
    last: Instant,
    /// What the buses were set to.
    buses: [Level; 4],
    /// Whether anybody has said a word yet.
    speaks: bool,
}

/// How loud a bus is, and how far it gives way to sounds and to speech, in decibels.
#[derive(Clone, Copy, PartialEq)]
struct Level {
    volume: f32,
    under: [f32; 2],
}

/// A sound that goes on.
struct Going {
    entity: Entity,
    id: u32,
    name: String,
    /// From 0 to 1, and then back to 0 before it ends.
    level: f32,
    sound: Sound,
    ends: bool,
    play: Playback,
    way: Way,
    /// In which bus it was started.
    bus: usize,
}

/// What stands between the ear and one sound.
#[derive(Clone, Copy, Debug, Default)]
struct Way {
    /// How it sounds, and how it is there.
    wall: f32,
    goal: f32,
    /// In which picture the rays were sent.
    asked: u64,
}

/// The echo around the ear, and who has asked which rays.
#[derive(Default)]
struct Space {
    /// Whether anything was changed, so that a game without rooms never sends a word about them.
    used: bool,
    slots: [Option<Slot>; ROOMS],
    measured: Option<(u32, Measured)>,
    /// Where that was, and how many seconds ago.
    measured_at: Option<(Vec3, f32)>,
    picture: u64,
    /// Who is next to be asked for its wall.
    turn: usize,
}

/// One of the two rooms of the mixer.
#[derive(Clone, Copy)]
struct Slot {
    answer: Answer,
    /// How much of it is heard. It follows `answer.part`.
    part: f32,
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
            band: Band::default(),
            library: 0,
            ear: Ear::Nowhere,
            going: Vec::new(),
            short: Vec::new(),
            space: Space::default(),
            next: FIRST,
            last: Instant::now(),
            buses: [Level { volume: 1., under: [0.; 2] }; 4],
            speaks: false,
        }
    }

    /// Once per picture, from where that was seen, and as loud as the player wants it.
    pub fn update(&mut self, around: &Around, wanted: &Preferences, library: &Library) {
        if let Device::Opening(thread) = &mut self.output
            && thread.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(Ok(device)) = thread.take().map(JoinHandle::join)
        {
            self.output = Device::Open(Box::new(device));
        }
        let now = Instant::now();
        let seconds = now.duration_since(std::mem::replace(&mut self.last, now)).as_secs_f32();
        self.listen(around, wanted, library, seconds);
        if let Device::Open(device) = &mut self.output {
            device.advance(0);
        }
        self.controller.collect();
    }

    /// The same without a clock and a device.
    fn listen(&mut self, around: &Around, wanted: &Preferences, library: &Library, seconds: f32) {
        if self.ear != around.ear {
            self.ear = around.ear;
            let _ = self.controller.listener(self.ear.listener());
        }
        let duck = self.band.duck(self.speaks);
        for (bus, volume) in wanted.loudness().into_iter().enumerate() {
            let level = Level { volume, under: if bus == MUSIC_BUS { duck } else { [0.; 2] } };
            let own = Bus {
                volume_db: linear_to_db(volume),
                mute: volume == 0.,
                duck: [(SOUND_BUS, -16., 0.7), (SPEECH_BUS, -32., 1.1)].map(|(by, threshold_db, release)| {
                    let depth_db = level.under[by - SOUND_BUS];
                    (depth_db < 0.).then_some(Duck { by, threshold_db, depth_db, release, ..Duck::default() })
                }),
                ..Bus::default()
            };
            // A full queue takes it with the next picture.
            if self.buses[bus] != level && self.controller.bus(bus, own).is_ok() {
                self.buses[bus] = level;
            }
        }
        let rooms = self.enter(around, seconds);
        self.go_on(around, &rooms, library, seconds);
        self.walls(around, &rooms, seconds);
    }

    /// Files that have changed are read again.
    fn refresh(&mut self, library: &Library) {
        if self.library != library.version() {
            self.library = library.version();
            self.clips.clear();
        }
    }

    /// Where a sound goes.
    fn bus(&self, sound: &Sound) -> usize {
        if sound.speech {
            return SPEECH_BUS;
        }
        let apart = self.buses[MUSIC_BUS].under[0] < 0. || self.buses[SOUND_BUS].volume != 1.;
        if apart { SOUND_BUS } else { 0 }
    }

    pub fn play(&mut self, sounds: Vec<Cue>, around: &Around, library: &Library) {
        self.refresh(library);
        let matters = around.matters();
        let rooms = if matters && !sounds.is_empty() { around.rooms() } else { Vec::new() };
        for Cue { sound, file } in sounds.into_iter().take(AT_ONCE) {
            self.speaks |= sound.speech;
            // A missing file was told by the session.
            let clip = self.clips.entry(file.clone()).or_insert_with(|| load(&file, library, false).ok());
            let Some(clip) = clip.clone() else { continue };
            // The first ones belonged to the music once.
            let next = self.ids.len() as u32 + 8;
            let id = *self.ids.entry(file).or_insert(next);
            let mut own = Player { polyphony: 8, bus: self.bus(&sound), ..player(id, &sound, 1., &self.ear) };
            let mut way = Way::default();
            if matters {
                // It can be over before the next picture, so it has to be right from the start.
                let near = self.ear.hears(&sound).loud > QUIET;
                if near && around.hearing().is_some_and(|hearing| hearing.walls) {
                    way.goal = around.wall(sound.place, &Cell::new(0));
                }
                way = Way { wall: way.goal, asked: self.space.picture, ..way };
                own.air = self.space.air(around, &rooms, sound.place, way.wall);
            }
            // A full queue loses a sound, which nobody misses among so many.
            if let Ok(play) = self.controller.play(own, clip)
                && matters
                && self.short.len() < 128
            {
                self.short.push((play, sound.place, way));
            }
        }
    }

    /// Find out in which rooms the ear is, and bring them into the two slots of the mixer.
    fn enter(&mut self, around: &Around, seconds: f32) -> Vec<Box3> {
        if !self.space.used && !around.matters() {
            return Vec::new();
        }
        self.space.used = true;
        self.space.picture += 1;
        self.space.measure(around, seconds);
        let rooms = around.rooms();
        let mut wanted = around.answers(&rooms, self.space.measured);
        wanted.truncate(ROOMS);
        if let [only] = wanted[..] {
            // The other slot is free for a place that somebody hears from outside.
            wanted.extend(self.elsewhere(around, &rooms, only.whose));
        }
        self.space.follow(&wanted, seconds);
        for (slot, own) in self.space.slots.iter().enumerate() {
            let level = |own: &Slot| Reverb {
                early: (own.answer.reverb.early * own.answer.level).min(4.),
                late: (own.answer.reverb.late * own.answer.level).min(4.),
                ..own.answer.reverb
            };
            // The same again costs nothing, and a full queue takes it with the next picture.
            let _ = self.controller.room(slot, own.as_ref().map(level));
        }
        rooms
    }

    /// The room of the loudest sound that is in another one than the ear.
    fn elsewhere(&self, around: &Around, rooms: &[Box3], own: Whose) -> Option<Answer> {
        let short = self.short.iter().map(|(_, place, _)| (*place, 0.5));
        let going = self.going.iter().map(|one| (one.sound.place, self.ear.hears(&one.sound).loud));
        let mut best: Option<(f64, Answer)> = None;
        for (place, loud) in short.chain(going).filter(|(_, loud)| *loud > QUIET) {
            let (Place::At(_) | Place::Flat(_)) = place else { continue };
            let Some((index, part)) = around.parts(rooms, at(place)).into_iter().next() else { continue };
            let answer = rooms[index].answer(0.);
            if part > 0.5 && answer.whose != own && best.is_none_or(|(most, _)| loud > most) {
                best = Some((loud, answer));
            }
        }
        best.map(|(_, answer)| answer)
    }

    /// Send some rays for the walls, and tell the mixer what the place does to each sound.
    fn walls(&mut self, around: &Around, rooms: &[Box3], seconds: f32) {
        if !self.space.used {
            return;
        }
        self.short.retain(|(play, ..)| play.playing());
        let hearing = around.hearing().filter(|hearing| hearing.walls);
        let (picture, ear) = (self.space.picture, self.ear);
        let short = self.short.iter_mut().map(|(play, place, way)| (&*play, *place, way, true));
        let going = self.going.iter_mut().map(|one| {
            let near = ear.hears(&one.sound).loud > QUIET;
            (&one.play, one.sound.place, &mut one.way, near)
        });
        let mut all: Vec<_> = short.chain(going).collect();
        let count = all.len();
        let spent = Cell::new(0);
        let most = hearing.map_or(0, |hearing| hearing.rays);
        for step in 0..count {
            let index = (self.space.turn + step) % count;
            let (_, place, way, near) = &mut all[index];
            if hearing.is_none() {
                way.goal = 0.;
            } else if *near && way.asked + 3 <= picture {
                if spent.get() >= most {
                    self.space.turn = index;
                    break;
                }
                way.asked = picture;
                way.goal = around.wall(*place, &spent);
            }
        }
        let near = 1. - (-seconds / OPENS).exp();
        for (play, place, way, _) in all {
            way.wall += (way.goal - way.wall) * near;
            if (way.wall - way.goal).abs() < 0.002 {
                way.wall = way.goal;
            }
            play.set_air(self.space.air(around, rooms, place, way.wall));
        }
    }

    /// The sounds that go on: begin the new ones, let the others follow their entities, and end those that are gone.
    fn go_on(&mut self, around: &Around, rooms: &[Box3], library: &Library, seconds: f32) {
        let is_there = |world: &World| world.first::<SoundSource>().is_some();
        if self.going.is_empty() && !around.world.is_some_and(is_there) {
            return;
        }
        self.refresh(library);
        let mut wanted: BTreeMap<Entity, Sound> = BTreeMap::new();
        if let Some(world) = around.world {
            for (entity, own) in world.all::<SoundSource>().filter(|(_, own)| own.repeat && own.plays()) {
                wanted.insert(entity, source(world, entity, own));
            }
        }
        let apart = self.bus(&Sound::new("", ()));
        for one in &mut self.going {
            match wanted.get(&one.entity).filter(|sound| sound.name == one.name && !one.ends) {
                Some(sound) => {
                    let new = one.level < 1. || *sound != one.sound || one.bus != apart;
                    one.level = (one.level + seconds / FADE).min(1.);
                    if new {
                        one.sound = sound.clone();
                        one.bus = apart;
                        let own = Player { bus: apart, ..player(one.id, &one.sound, one.level, &self.ear) };
                        let _ = self.controller.update(own);
                    }
                    wanted.remove(&one.entity);
                }
                None => {
                    one.ends = true;
                    one.level -= seconds / FADE;
                    let _ = if one.level > 0. {
                        let own = Player { bus: one.bus, ..player(one.id, &one.sound, one.level, &self.ear) };
                        self.controller.update(own)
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
            let file = lasting(&sound.name, Some(entity), library);
            let Some(source) = going(&file, library, &mut self.clips) else { continue };
            // Quiet at first, so that the beginning of a level is no bang.
            let mut own = Player { bus: apart, ..player(id, &sound, 0., &self.ear) };
            let mut way = Way::default();
            if self.space.used {
                if around.hearing().is_some_and(|hearing| hearing.walls) {
                    way.goal = around.wall(sound.place, &Cell::new(0));
                }
                way.wall = way.goal;
                own.air = self.space.air(around, rooms, sound.place, way.wall);
            }
            if let Ok(play) = self.controller.play(own, source) {
                self.next = FIRST + (self.next + 1 - FIRST) % (FIRST_LAYER - FIRST);
                let name = sound.name.clone();
                self.going.push(Going { entity, id, name, level: 0., sound, ends: false, play, way, bus: apart });
            }
        }
    }

    /// What is wanted now, and the short sounds on its beat. Call it once per picture.
    pub fn music(&mut self, wanted: Option<&Tune>, stingers: Vec<String>, library: &Library) {
        self.refresh(library);
        self.band.follow(wanted, &mut self.controller, library, &mut self.clips);
        for name in stingers {
            self.band.sting(&name, &mut self.controller, library, &mut self.clips);
        }
    }
}

/// Where a sound is, for the walls and rooms. One that is everywhere is not asked for.
fn at(place: Place) -> Vec3 {
    match place {
        Place::Everywhere => Vec3::ZERO,
        Place::At(at) => at,
        Place::Flat(at) => Vec3::new(at.x, at.y, 0.),
    }
}

impl Space {
    /// Send the rays that tell the size of the place, now and then, and when the ear has moved.
    fn measure(&mut self, around: &Around, seconds: f32) {
        let head = around.head().filter(|_| around.hearing().is_some_and(|hearing| hearing.measure));
        let Some((head, _)) = head else {
            self.measured = None;
            self.measured_at = None;
            return;
        };
        let far = around.metre() * 0.4;
        if let Some((there, since)) = &mut self.measured_at {
            *since += seconds;
            if *since < 0.15 || *since < 1. && (*there - head).length() < f64::from(far) {
                return;
            }
        }
        self.measured_at = Some((head, 0.));
        let new = around.measure(&Cell::new(0));
        self.measured = match (self.measured, new) {
            (Some((number, old)), Some(new)) if old.is_like(&new) => Some((number, old)),
            (old, Some(new)) => Some((old.map_or(0, |(number, _)| number) + 1, new)),
            (_, None) => None,
        };
    }

    /// Bring the wanted rooms into the slots. One that is still heard is not thrown out.
    fn follow(&mut self, wanted: &[Answer], seconds: f32) {
        for slot in self.slots.iter_mut().flatten() {
            slot.answer.part = 0.;
        }
        for new in wanted {
            let same = |slot: &Slot| slot.answer.whose == new.whose;
            let index = self.slots.iter().position(|slot| slot.as_ref().is_some_and(same));
            let free = || self.slots.iter().position(Option::is_none);
            let left = || {
                let gone = |slot: &Slot| slot.answer.part == 0. && slot.part < 0.02;
                let isnt_wanted = |slot: &Slot| wanted.iter().all(|other| other.whose != slot.answer.whose);
                self.slots.iter().position(|slot| slot.as_ref().is_some_and(|slot| gone(slot) && isnt_wanted(slot)))
            };
            let known = index.is_some();
            let Some(index) = index.or_else(free).or_else(left) else { continue };
            // Whoever begins to hear is in the room already, and does not come in.
            let first = self.slots.iter().all(Option::is_none);
            let part = self.slots[index].filter(|_| known).map_or(if first { new.part } else { 0. }, |slot| slot.part);
            self.slots[index] = Some(Slot { answer: *new, part });
        }
        let near = 1. - (-seconds / ENTERS).exp();
        for slot in self.slots.iter_mut().flatten() {
            slot.part += (slot.answer.part - slot.part) * near;
        }
    }

    /// What the place does to one sound.
    fn air(&self, around: &Around, rooms: &[Box3], place: Place, wall: f32) -> Air {
        let mut air = Air { wall, rooms: [0.; ROOMS] };
        if place == Place::Everywhere {
            return Air::default();
        }
        let own = around.parts(rooms, at(place));
        let mut dull = 0f32;
        for (slot, send) in self.slots.iter().zip(&mut air.rooms) {
            let Some(slot) = slot else { continue };
            let inside = own.iter().find(|(index, _)| rooms[*index].answer(0.).whose == slot.answer.whose);
            let inside = inside.map_or(0., |(_, part)| *part);
            // Everything that reaches the ear sounds in its room. From another one its own echo comes along.
            *send = slot.part.max(inside * 0.7).clamp(0., 1.);
            dull = dull.max(slot.answer.dull * slot.part.max(inside));
        }
        air.wall = (1. - (1. - wall) * (1. - dull)).clamp(0., 1.);
        air
    }
}

/// The music: one piece that plays, and one that waits for its bar.
#[derive(Default)]
struct Band {
    playing: Option<Playing>,
    /// Its files are being opened.
    coming: Option<(Tune, Piece, Receiver<Result<Vec<Source>>>)>,
    /// What cannot be played, so that nobody tries again in each picture.
    failed: Option<(String, u32)>,
    next: u32,
}

struct Playing {
    tune: Tune,
    piece: Piece,
    /// The files were read at this state of the library.
    version: u32,
    ids: Vec<u32>,
    plays: Vec<Playback>,
    levels: Vec<f32>,
    /// It has been given to the mixer, and its bar has not come.
    waits: bool,
}

fn level(volume: f32) -> f32 {
    linear_to_db(volume * VOLUME)
}

impl Playing {
    fn files(piece: &Piece) -> Vec<&str> {
        piece.layers.values().map(|layer| layer.file.as_str()).collect()
    }
    /// The moment of the next beat or bar.
    fn moment(&self, change: Change) -> Option<Moment> {
        let (id, play) = (*self.ids.first()?, self.plays.first()?);
        let seconds = self.piece.next(change, play.position()?, play.duration())?;
        Some(Moment { id, seconds })
    }
    /// Let the layers follow the heat.
    fn heat(&mut self, controller: &mut Controller) {
        let volume = self.tune.volume;
        for (index, (_, own)) in self.piece.levels(self.tune.heat).enumerate() {
            let (Some(id), Some(old)) = (self.ids.get(index), self.levels.get_mut(index)) else { continue };
            let wanted = own * volume;
            if (wanted - *old).abs() < 0.004 && (wanted > 0.) == (*old > 0.) {
                continue;
            }
            let own = Player {
                id: *id,
                volume_db: level(wanted),
                bus: MUSIC_BUS,
                glide: self.piece.fade,
                ..Player::default()
            };
            if controller.update(own).is_ok() {
                *old = wanted;
            }
        }
    }
}

impl Band {
    /// How far the music gives way to sounds and to speech, in decibels.
    fn duck(&self, speaks: bool) -> [f32; 2] {
        let duck = self.playing.as_ref().map_or(0., |own| own.piece.duck);
        [-9. * duck, if speaks { -15. * duck.max(0.6) } else { 0. }]
    }

    fn ids(&mut self, count: usize) -> Vec<u32> {
        let ids = (0..count as u32).map(|i| FIRST_LAYER + self.next.wrapping_add(i) % FIRST_LAYER).collect();
        self.next = self.next.wrapping_add(count as u32);
        ids
    }

    fn follow(
        &mut self,
        wanted: Option<&Tune>,
        controller: &mut Controller,
        library: &Library,
        clips: &mut HashMap<String, Option<Clip>>,
    ) {
        if let Some(own) = &mut self.playing
            && own.waits
        {
            // One that waits is at the beginning, whoever goes on is not.
            own.waits = own.plays.first().is_some_and(|play| play.position() == Some(0.));
            if own.waits {
                return;
            }
        }
        self.arrive(controller);
        let name = |tune: Option<&Tune>| tune.map(|tune| tune.name.clone());
        let now = self.coming.as_ref().map(|(tune, ..)| tune).or(self.playing.as_ref().map(|own| &own.tune));
        if name(wanted) == name(now) {
            if let (Some((tune, ..)), Some(wanted)) = (&mut self.coming, wanted) {
                tune.clone_from(wanted);
            }
            if let (Some(own), None, Some(wanted)) = (&mut self.playing, &self.coming, wanted) {
                own.tune.clone_from(wanted);
                if own.version != library.version() {
                    own.version = library.version();
                    // New numbers count at once. Other files are another piece.
                    if let Ok(piece) = Score::read(&wanted.name, library).map(|score| score.piece()) {
                        if Playing::files(&piece) != Playing::files(&own.piece) {
                            let tune = wanted.clone();
                            return self.begin(tune, piece, controller, library, clips);
                        }
                        own.piece = piece;
                    }
                }
                own.heat(controller);
            }
            return;
        }
        self.coming = None;
        let Some(wanted) = wanted else { return self.end(controller) };
        let failed = (wanted.name.clone(), library.version());
        if self.failed.as_ref() == Some(&failed) {
            return;
        }
        match Score::read(&wanted.name, library) {
            Ok(score) => self.begin(wanted.clone(), score.piece(), controller, library, clips),
            // The session has told it.
            Err(_) => {
                self.failed = Some(failed);
                self.end(controller);
            }
        }
    }

    fn end(&mut self, controller: &mut Controller) {
        if let Some(own) = self.playing.take() {
            let _ = controller.stop_at(&own.ids, None, if own.piece.tempo.is_some() { own.piece.fade } else { 0. });
        }
    }

    /// Open the files of a piece. A single one plays at once.
    fn begin(
        &mut self,
        tune: Tune,
        piece: Piece,
        controller: &mut Controller,
        library: &Library,
        clips: &mut HashMap<String, Option<Clip>>,
    ) {
        let files = Playing::files(&piece);
        let waits = self.playing.as_ref().is_some_and(|own| own.piece.tempo.is_some()) && tune.change != Change::Now;
        if files.len() == 1 && !waits {
            self.end(controller);
            if let Some(source) = going(files[0], library, clips) {
                self.start(tune, piece, vec![source], None, controller, library.version());
            } else {
                self.failed = Some((tune.name, library.version()));
            }
            return;
        }
        let music = |file: &str| library.sound(file).ok().map(|sound| sound.data().to_vec());
        let streams: Option<Vec<_>> =
            files
                .iter()
                .map(|file| {
                    if is_stream(file, library) {
                        music(file).map(|bytes| Arc::<[u8]>::from(bytes).into())
                    } else {
                        None
                    }
                })
                .collect();
        let sources = match streams {
            Some(streams) => Source::ogg_group(streams, true, 0.),
            None => {
                // Recordings without compression are there at once.
                let all: Vec<_> = files.iter().filter_map(|file| going(file, library, clips)).collect();
                let (send, receive) = std::sync::mpsc::channel();
                let _ = send.send(Ok(all));
                Ok(receive)
            }
        };
        match sources {
            Ok(sources) => self.coming = Some((tune, piece, sources)),
            Err(_) => self.failed = Some((tune.name, library.version())),
        }
        self.arrive_from(library.version(), controller);
    }

    fn arrive(&mut self, controller: &mut Controller) {
        let version = self.playing.as_ref().map_or(0, |own| own.version);
        self.arrive_from(version, controller);
    }
    /// If the files are open, let them begin with the next bar.
    fn arrive_from(&mut self, version: u32, controller: &mut Controller) {
        let Some((tune, piece, sources)) = &self.coming else { return };
        match sources.try_recv() {
            Ok(Ok(sources)) if sources.len() == piece.layers.len() => {
                let (tune, piece) = (tune.clone(), piece.clone());
                self.coming = None;
                let at = self.playing.as_ref().and_then(|own| own.moment(tune.change));
                if let Some(old) = self.playing.take() {
                    let fade = if at.is_some() || old.piece.tempo.is_none() { old.piece.leaves() } else { 0.5 };
                    let _ = controller.stop_at(&old.ids, at, fade);
                }
                self.start(tune, piece, sources, at, controller, version);
            }
            Err(TryRecvError::Empty) => {}
            _ => {
                self.failed = Some((tune.name.clone(), version));
                self.coming = None;
            }
        }
    }

    fn start(
        &mut self,
        tune: Tune,
        piece: Piece,
        sources: Vec<Source>,
        at: Option<Moment>,
        controller: &mut Controller,
        version: u32,
    ) {
        let ids = self.ids(sources.len());
        let levels: Vec<f32> = piece.levels(tune.heat).map(|(_, own)| own * tune.volume).collect();
        let one = |((id, volume), source): ((&u32, &f32), Source)| {
            (Player { id: *id, volume_db: level(*volume), bus: MUSIC_BUS, at, ..Player::default() }, source)
        };
        if let Ok(plays) = controller.play_together(ids.iter().zip(&levels).zip(sources).map(one)) {
            self.playing = Some(Playing { tune, piece, version, ids, plays, levels, waits: at.is_some() });
        }
    }

    /// A short sound on the next beat of what plays.
    fn sting(
        &mut self,
        name: &str,
        controller: &mut Controller,
        library: &Library,
        clips: &mut HashMap<String, Option<Clip>>,
    ) {
        let own = self.playing.as_ref();
        let file = own.and_then(|own| own.piece.stingers.get(name)).cloned().unwrap_or_else(|| name.to_owned());
        let at = own.filter(|own| !own.waits).and_then(|own| own.moment(Change::Beat));
        let volume = own.map_or(1., |own| own.piece.volume * own.tune.volume);
        let file = lasting(&file, None, library);
        let clip = clips.entry(file.clone()).or_insert_with(|| load(&file, library, false).ok()).clone();
        if let Some(clip) = clip {
            let id = self.ids(1)[0];
            // It has to stand out from the layers.
            let volume_db = level(volume) + 3.;
            let _ = controller.play(Player { id, volume_db, bus: MUSIC_BUS, at, ..Player::default() }, clip);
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

/// Whether a file is decoded while it plays.
fn is_stream(file: &str, library: &Library) -> bool {
    file.ends_with(".ogg") || !file.contains('.') && !is_own(file, library) && library.is_stream(file)
}

/// Something without an end.
fn going(file: &str, library: &Library, clips: &mut HashMap<String, Option<Clip>>) -> Option<Source> {
    if is_stream(file, library) {
        // Decoded while it plays.
        let bytes: Arc<[u8]> = library.sound(file).ok()?.data().into();
        return Source::ogg(bytes, true, 0.).ok();
    }
    // Under another name than the short one of the same file.
    let clip = clips.entry(format!("{file} goes on")).or_insert_with(|| load(file, library, true).ok());
    clip.clone().map(Source::from)
}

#[cfg(test)]
mod tests;

#[test]
fn a_misspelt_sound_is_told_with_the_right_one() {
    let library = Library::new(std::env::temp_dir().join("no such folder"));
    assert!(load("expolsion", &library, false).err().unwrap().fix.contains("`explosion`"));
    assert!(load("frie", &library, false).err().unwrap().fix.contains("`fire`"));
}
