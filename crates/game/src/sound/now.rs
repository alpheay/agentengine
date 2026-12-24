//! What can be heard at the moment, for the loudspeaker and for somebody who has none.
use super::SoundSource;
use super::ear::Ear;
use super::speaker::find;
use crate::game::{Place, Sound};
use crate::inspect::round;
use crate::library::Library;
use agentengine_core::{Fault, Tick, Vec2};
use agentengine_reflect::{Value, json};
use agentengine_world::{Entity, Transform, Transform2, World};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// So many ticks after its beginning a short sound still counts as one of the moment.
const RECENT: u64 = 60;

/// Where the sounds of an entity come from. An entity without a place takes that of the one that it belongs to.
pub fn place_of(world: &World, entity: Entity) -> Place {
    let mut above = Some(entity);
    while let Some(one) = above {
        if world.has::<Transform>(one) {
            return Place::At(world.global(one).origin);
        }
        if world.has::<Transform2>(one) {
            return Place::Flat(flat(world, one));
        }
        above = world.parent(one);
    }
    Place::Everywhere
}
fn flat(world: &World, entity: Entity) -> Vec2 {
    let mut at = Vec2::ZERO;
    let mut above = Some(entity);
    while let Some(one) = above {
        if let Some(place) = world.get::<Transform2>(one) {
            at = place.matrix() * at;
        }
        above = world.parent(one);
    }
    at
}

/// The sound that an entity makes all the time.
pub fn source(world: &World, entity: Entity, source: &SoundSource) -> Sound {
    Sound {
        volume: source.volume,
        pitch: source.pitch,
        range: source.range,
        by: Some(entity),
        ..Sound::new(&source.file, place_of(world, entity))
    }
}

/// Not a part of the state: it only looks at that.
#[derive(Default)]
pub struct Now {
    /// The entities whose [`SoundSource`] plays, with its file.
    playing: BTreeMap<Entity, String>,
    recent: VecDeque<(Tick, String, Sound)>,
    music: Option<String>,
    /// Files that are known to exist, or not.
    looked: BTreeSet<String>,
    library: u32,
}

impl Now {
    /// After a jump to another moment: what plays there is not new.
    pub fn jump(&mut self, world: Option<&World>) {
        self.recent.clear();
        self.playing = world.map(playing).unwrap_or_default();
    }

    /// After each tick. Adds the sounds of entities that are new to those that the tick has told, and returns what the
    /// log should tell.
    pub fn hear(
        &mut self,
        world: Option<&World>,
        tick: Tick,
        sounds: &mut Vec<Sound>,
        music: Option<&Option<String>>,
    ) -> Vec<Value> {
        let mut told = Vec::new();
        if let Some(music) = music
            && *music != self.music
        {
            self.music.clone_from(music);
            told.push(json!({"level": "debug", "music": music}));
        }
        if let Some(world) = world
            && !self.is_same(world)
        {
            let now = playing(world);
            for (entity, file) in now.iter().filter(|(entity, file)| self.playing.get(entity) != Some(file)) {
                let Some(own) = world.get::<SoundSource>(*entity) else { continue };
                let sound = source(world, *entity, own);
                if own.repeat {
                    let mut event = event(&sound, &world.label(*entity));
                    event["goes_on"] = true.into();
                    told.push(event);
                } else {
                    debug_assert_eq!(sound.name, *file);
                    sounds.push(sound);
                }
            }
            for (entity, file) in self.playing.iter().filter(|(entity, _)| !now.contains_key(entity)) {
                let name = if world.contains(*entity) { world.label(*entity) } else { "an entity that is gone".into() };
                told.push(json!({"level": "debug", "sound": file, "by": name, "ends": true}));
            }
            self.playing = now;
        }
        while self.recent.front().is_some_and(|(at, ..)| at.0 + RECENT <= tick.0) {
            self.recent.pop_front();
        }
        for sound in sounds {
            let by = sound.by.zip(world).filter(|(entity, world)| world.contains(*entity));
            let by = by.map(|(entity, world)| world.label(entity)).unwrap_or_default();
            told.push(event(sound, &by));
            self.recent.push_back((tick, by, sound.clone()));
        }
        told
    }

    /// Whether nothing has begun or ended, as in most ticks.
    fn is_same(&self, world: &World) -> bool {
        let mut count = 0;
        world.all::<SoundSource>().filter(|(_, own)| own.plays()).all(|(entity, own)| {
            count += 1;
            self.playing.get(&entity) == Some(&own.file)
        }) && count == self.playing.len()
    }

    /// Files that are named and do not exist or cannot be read, each once.
    pub fn problems(&mut self, world: Option<&World>, sounds: &[Sound], library: &Library) -> Vec<Fault> {
        if self.library != library.version() {
            self.library = library.version();
            self.looked.clear();
        }
        let short = sounds.iter().map(|sound| (&sound.name, sound.by));
        let long = self.playing.iter().map(|(entity, file)| (file, Some(*entity)));
        let mut faults = Vec::new();
        for (file, by) in short.chain(long).chain(self.music.iter().map(|file| (file, None))) {
            if self.looked.contains(file) {
                continue;
            }
            self.looked.insert(file.clone());
            if let Err(fault) = find(file, library) {
                let by = by.zip(world).map(|(entity, world)| format!("the sound of `{}`: ", world.label(entity)));
                faults.push(Fault { cause: format!("{}{}", by.unwrap_or_default(), fault.cause), ..fault });
            }
        }
        faults
    }

    /// What somebody at this place hears, the loudest first. The player has chosen how loud everything and the music is.
    pub fn list(
        &self,
        world: Option<&World>,
        tick: Tick,
        ear: &Ear,
        [all_of_it, music]: [f32; 2],
        most: usize,
    ) -> Vec<Value> {
        let all_of_it = f64::from(all_of_it);
        let mut all: Vec<(f64, Value)> = Vec::new();
        if let Some(file) = &self.music {
            let loud = f64::from(super::speaker::MUSIC_VOLUME * music) * all_of_it;
            all.push((loud, json!({"music": file, "loud": round(loud, 2)})));
        }
        let mut add = |sound: &Sound, by: &str, when: (&str, Value)| {
            let heard = ear.hears(sound);
            let loud = heard.loud * all_of_it;
            let mut entry = json!({"sound": sound.name, "loud": round(loud, 3)});
            if !by.is_empty() {
                entry["by"] = by.into();
            }
            if let Some(distance) = heard.distance {
                entry["distance"] = json!(round(distance, 2));
                entry["side"] = match heard.side {
                    side if side < -0.15 => "left".into(),
                    side if side > 0.15 => "right".into(),
                    _ => "middle".into(),
                };
            }
            entry[when.0] = when.1;
            all.push((loud, entry));
        };
        for (entity, own) in world.into_iter().flat_map(World::all::<SoundSource>) {
            if let Some(world) = world.filter(|_| own.repeat && own.plays()) {
                add(&source(world, entity, own), &world.label(entity), ("goes_on", true.into()));
            }
        }
        for (at, by, sound) in &self.recent {
            add(sound, by, ("ticks_ago", tick.0.saturating_sub(at.0).into()));
        }
        // Equal ones stay in their order.
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        all.into_iter().map(|(_, entry)| entry).take(most).collect()
    }
}

fn playing(world: &World) -> BTreeMap<Entity, String> {
    let all = world.all::<SoundSource>().filter(|(_, source)| source.plays());
    all.map(|(entity, source)| (entity, source.file.clone())).collect()
}

fn event(sound: &Sound, by: &str) -> Value {
    let mut event = json!({"level": "debug", "sound": sound.name});
    if !by.is_empty() {
        event["by"] = by.into();
    }
    match sound.place {
        Place::Everywhere => {}
        Place::At(at) => event["at"] = json!([round(at.x(), 2), round(at.y(), 2), round(at.z(), 2)]),
        Place::Flat(at) => event["at"] = json!([round(at.x(), 2), round(at.y(), 2)]),
    }
    if sound.volume != 1. {
        event["volume"] = json!(round(sound.volume.into(), 2));
    }
    event
}
