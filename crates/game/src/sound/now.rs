//! What can be heard at the moment, for the loudspeaker and for somebody who has none.
use super::names::{Turns, find, lasting};
use super::score::{Score, Tune, VOLUME};
use super::space::{Around, Whose};
use super::{Music, SoundSource};
use crate::game::{Place, Sound};
use crate::inspect::round;
use crate::library::Library;
use agentengine_core::{Fault, Tick, Vec2};
use agentengine_reflect::{Value, json};
use agentengine_world::{Entity, Transform, Transform2, World};
use std::cell::Cell;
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

/// A short sound that begins, for the loudspeaker.
#[derive(Clone, Debug)]
pub struct Cue {
    pub sound: Sound,
    /// Which of its files it is this time, or its name.
    pub file: String,
}
impl Cue {
    /// One of the interface.
    pub fn plain(sound: Sound, library: &Library) -> Self {
        let file = lasting(&sound.name, None, library);
        Self { sound, file }
    }
}

/// What a tick has asked of the music.
#[derive(Clone, Copy, Default)]
pub struct Asked<'a> {
    pub music: Option<&'a Option<String>>,
    pub heat: Option<f32>,
    pub stingers: &'a [String],
}

/// Not a part of the state: it only looks at that.
#[derive(Default)]
pub struct Now {
    /// The entities whose [`SoundSource`] plays, with its file.
    playing: BTreeMap<Entity, String>,
    recent: VecDeque<(Tick, String, Cue)>,
    turns: Turns,
    /// What the scene wants to be played, or else the code.
    pub tune: Option<Tune>,
    asked: Option<String>,
    heat: f32,
    /// Files that are known to exist, or not.
    looked: BTreeSet<String>,
    library: u32,
}

impl Now {
    /// After a jump to another moment: what plays there is not new.
    pub fn jump(&mut self, world: Option<&World>) {
        self.recent.clear();
        self.turns = Turns::default();
        self.playing = world.map(playing).unwrap_or_default();
    }

    /// After each tick. Returns what begins, with the sounds of entities that are new, and what the log should tell.
    pub fn hear(
        &mut self,
        world: Option<&World>,
        tick: Tick,
        mut sounds: Vec<Sound>,
        asked: Asked,
        library: &Library,
    ) -> (Vec<Cue>, Vec<Value>) {
        let mut told = Vec::new();
        if let Some(music) = asked.music {
            self.asked.clone_from(music);
        }
        self.heat = asked.heat.map_or(self.heat, |heat| if heat.is_finite() { heat.clamp(0., 1.) } else { 0. });
        let tune = match world.and_then(|world| world.first::<Music>()) {
            Some((_, music)) => Tune::of(music),
            None => self.asked.clone().map(|name| Tune { heat: self.heat, ..Tune::new(name) }),
        };
        let name = |tune: &Option<Tune>| tune.as_ref().map(|tune| tune.name.clone());
        if name(&tune) != name(&self.tune) {
            told.push(json!({"level": "debug", "music": name(&tune)}));
        }
        self.tune = tune;
        told.extend(asked.stingers.iter().map(|name| json!({"level": "debug", "stinger": name})));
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
        let mut cues = Vec::with_capacity(sounds.len());
        for sound in sounds {
            let by = sound.by.zip(world).filter(|(entity, world)| world.contains(*entity));
            let by = by.map(|(entity, world)| world.label(entity)).unwrap_or_default();
            let cue = Cue { file: self.turns.next(&sound.name, library), sound };
            let mut event = event(&cue.sound, &by);
            if cue.file != cue.sound.name {
                event["file"] = cue.file.as_str().into();
            }
            told.push(event);
            self.recent.push_back((tick, by, cue.clone()));
            cues.push(cue);
        }
        (cues, told)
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
    pub fn problems(
        &mut self,
        world: Option<&World>,
        sounds: &[Cue],
        stingers: &[String],
        library: &Library,
    ) -> Vec<Fault> {
        if self.library != library.version() {
            self.library = library.version();
            self.looked.clear();
        }
        let short = sounds.iter().map(|cue| (&cue.sound.name, cue.sound.by));
        let long = self.playing.iter().map(|(entity, file)| (file, Some(*entity)));
        let mut faults = Vec::new();
        if let Some(tune) = &self.tune {
            let score = |looked: &mut BTreeSet<String>, faults: &mut Vec<Fault>| {
                // Another key than the sound of this name.
                let new = looked.insert(format!("music {}", tune.name));
                let score = if new || !stingers.is_empty() { Score::read(&tune.name, library) } else { return None };
                score
                    .map_err(|all| {
                        if new {
                            faults.extend(all)
                        }
                    })
                    .ok()
                    .map(|score| score.piece())
            };
            let piece = score(&mut self.looked, &mut faults);
            for name in stingers {
                let known = piece.as_ref().is_some_and(|piece| piece.stingers.contains_key(name));
                if !known && self.looked.insert(format!("stinger {name}")) && find(name, library).is_err() {
                    let known = piece.iter().flat_map(|piece| piece.stingers.keys()).map(String::as_str);
                    let advice = agentengine_reflect::closest(name, known);
                    let fix =
                        format!("write it below `[stingers]` of `assets/music/{}.toml`, or name a file", tune.name);
                    let fix = if advice.is_empty() { fix } else { format!("{advice}; or {fix}") };
                    faults.push(Fault::new(format!("the music `{}` has no stinger `{name}`", tune.name)).fix(fix));
                }
            }
        }
        for (file, by) in short.chain(long) {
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

    /// What somebody at this place hears, the loudest first. The player has chosen how loud everything, the music, the
    /// sounds and the speech are.
    pub fn list(
        &self,
        around: &Around,
        tick: Tick,
        library: &Library,
        [all_of_it, music, sounds, speech]: [f32; 4],
        most: usize,
    ) -> Vec<Value> {
        let (world, all_of_it) = (around.world, f64::from(all_of_it));
        let mut all: Vec<(f64, Value)> = Vec::new();
        if let Some(tune) = &self.tune {
            let whole = f64::from(VOLUME * music * tune.volume) * all_of_it;
            match Score::read(&tune.name, library) {
                Ok(Score::Piece(piece)) => {
                    let layers: Vec<_> = piece.levels(tune.heat).map(|(name, own)| (name, f64::from(own))).collect();
                    let loud = layers.iter().map(|(_, own)| own * own).sum::<f64>().sqrt() * whole;
                    let layers: serde_json::Map<String, Value> =
                        layers.into_iter().map(|(name, own)| (name.into(), round(own, 2).into())).collect();
                    let heat = round(tune.heat.into(), 2);
                    all.push((
                        loud,
                        json!({"music": tune.name, "loud": round(loud, 2), "heat": heat, "layers": layers}),
                    ));
                }
                _ => all.push((whole, json!({"music": tune.name, "loud": round(whole, 2)}))),
            }
        }
        let hearing = around.hearing().filter(|hearing| hearing.walls);
        let mut add = |sound: &Sound, by: &str, when: (&str, Value)| {
            let heard = around.ear.hears(sound);
            let mut loud = heard.loud * all_of_it * f64::from(if sound.speech { speech } else { sounds });
            let wall = if hearing.is_some() && loud > 0. { around.wall(sound.place, &Cell::new(0)) } else { 0. };
            loud *= f64::from(agentengine_audio::db_to_linear(-14. * wall));
            let mut entry = json!({"sound": sound.name, "loud": round(loud, 3)});
            if wall > 0.02 {
                entry["muffled"] = json!(round(wall.into(), 2));
            }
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
        for (at, by, cue) in &self.recent {
            add(&cue.sound, by, ("ticks_ago", tick.0.saturating_sub(at.0).into()));
        }
        // Equal ones stay in their order.
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        all.into_iter().map(|(_, entry)| entry).take(most).collect()
    }

    /// The rooms that the ear is in, the one that is heard most first.
    pub fn echo(around: &Around) -> Vec<Value> {
        let measures = around.hearing().is_some_and(|hearing| hearing.measure);
        let measured = if measures { around.measure(&Cell::new(0)) } else { None };
        let answers = around.answers(&around.rooms(), measured.map(|measured| (0, measured)));
        let told = answers.into_iter().map(|answer| {
            let name = match answer.whose {
                Whose::Room(entity) => around.world.map(|world| world.label(entity)).unwrap_or_default(),
                Whose::Measured(_) => "measured".into(),
            };
            json!({
                "room": name,
                "part": round(answer.part.into(), 2),
                "seconds": round(answer.reverb.decay[1].into(), 2),
                "size": answer.reverb.size.map(|side| round(side.into(), 1)),
            })
        });
        told.collect()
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
