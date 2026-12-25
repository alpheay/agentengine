//! What a name of a sound stands for: a sound of the engine, a file, or several files that take turns.
use super::made::{LOOPS, SOUNDS};
use super::parts::{Music, SoundSource, Sounds};
use super::score::Score;
use crate::library::Library;
use agentengine_core::{Fault, Result};
use agentengine_reflect::closest;
use agentengine_world::{Entity, Random, World};
use std::collections::BTreeMap;

fn own() -> impl Iterator<Item = &'static str> {
    SOUNDS.iter().chain(&LOOPS).map(|(name, _)| *name)
}

/// Whether the engine makes this sound. A file with the name of one takes its place.
pub fn is_own(name: &str, library: &Library) -> bool {
    own().any(|own| own == name) && !library.is_sound(name)
}

/// Whether there is such a sound, without making it.
pub fn find(name: &str, library: &Library) -> Result<()> {
    if is_own(name, library) || !library.takes(name).is_empty() {
        return Ok(());
    }
    let found = library.sound(name).map(drop);
    if name.contains('.') {
        return found;
    }
    // A file that is there and damaged says so itself.
    found.map_err(|fault| match library.is_sound(name) {
        true => fault,
        false => Fault::new(format!("there is no sound `{name}`"))
            .fix(format!("{}; or put `{name}.wav` or `{name}.ogg` below `assets`", closest(name, own()))),
    })
}

/// What the entities would play and nobody has. A game tells it only once it plays.
pub fn problems(world: &World, library: &Library) -> Vec<Fault> {
    let mut faults = Vec::new();
    let mut ask = |entity, name: &String| {
        if let Err(fault) = if name.is_empty() { Ok(()) } else { find(name, library) } {
            let cause = format!("the sound of `{}`: {}", world.label(entity), fault.cause);
            faults.push(Fault { cause, ..fault });
        }
    };
    for (entity, source) in world.all::<SoundSource>() {
        ask(entity, &source.file);
    }
    for (entity, own) in world.all::<Sounds>() {
        let known = [&own.footstep, &own.jump, &own.land, &own.hit, &own.touch];
        known.into_iter().chain(own.events.values()).for_each(|name| ask(entity, name));
    }
    for (_, music) in world.all::<Music>().filter(|(_, music)| !music.name.is_empty()) {
        faults.extend(Score::read(&music.name, library).err().into_iter().flatten());
    }
    faults
}

/// A number that belongs to a text.
fn number(text: &str) -> u64 {
    // FNV-1a
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
}

/// Gives each name its files in turn, so that no two steps in a row are the same.
#[derive(Clone, Debug, Default)]
pub struct Turns(BTreeMap<String, u32>);

impl Turns {
    /// The file for this time. By chance, but the same in each run: every file once, then all in another order.
    pub fn next(&mut self, name: &str, library: &Library) -> String {
        let files = library.takes(name);
        let count = files.len() as u32;
        if count < 2 {
            return files.first().map_or_else(|| name.to_owned(), Clone::clone);
        }
        let time = self.0.entry(name.to_owned()).or_default();
        let (round, place) = (*time / count, *time % count);
        *time = time.wrapping_add(1);
        files[order(name, round, count)[place as usize]].clone()
    }
}

/// All files once. The first is never the last one of the round before.
fn order(name: &str, round: u32, count: u32) -> Vec<usize> {
    let shuffled = |round: u32| {
        let mut all: Vec<usize> = (0..count as usize).collect();
        let mut random = Random::new(number(name) ^ u64::from(round) << 40);
        for i in (1..all.len()).rev() {
            all.swap(i, random.whole(0, i as i64) as usize);
        }
        all
    };
    let mut all = shuffled(round);
    if count == 2 {
        // There is only one way to do it.
        return shuffled(0);
    }
    if let Some(before) = round.checked_sub(1).map(|before| order_end(&shuffled, before))
        && all[0] == before
    {
        all.swap(0, 1);
    }
    all
}
/// What the round before has ended with. The swap at its beginning does not reach the end of three or more.
fn order_end(shuffled: &dyn Fn(u32) -> Vec<usize>, round: u32) -> usize {
    shuffled(round).last().copied().unwrap_or_default()
}

/// The file of a sound that goes on: always the same for an entity.
pub fn lasting(name: &str, by: Option<Entity>, library: &Library) -> String {
    let files = library.takes(name);
    let by = by.map_or(0, Entity::to_bits);
    match files.len() {
        0 => name.to_owned(),
        count => files[(Random::new(by ^ number(name)).bits() % count as u64) as usize].clone(),
    }
}

/// `step-wood` for `step` on wood, if there is such a sound.
pub fn on(name: &str, surface: Option<&str>, library: &Library) -> String {
    if let Some(surface) = surface.filter(|surface| !surface.is_empty() && !name.is_empty()) {
        // An ending stays the ending: `boot.wav` becomes `boot-wood.wav`.
        let special = match name.rsplit_once('.') {
            Some((stem, ending)) if !ending.contains('/') => format!("{stem}-{surface}.{ending}"),
            _ => format!("{name}-{surface}"),
        };
        if exists(&special, library) {
            return special;
        }
    }
    name.to_owned()
}
fn exists(name: &str, library: &Library) -> bool {
    own().any(|own| own == name) || !library.takes(name).is_empty() || library.is_sound(name)
}

#[test]
fn all_take_their_turn_and_none_comes_twice() {
    for count in 2..7 {
        let mut last = usize::MAX;
        let mut seen = Vec::new();
        for round in 0..40 {
            let all = order("step", round, count);
            let mut sorted = all.clone();
            sorted.sort_unstable();
            assert_eq!(sorted, (0..count as usize).collect::<Vec<_>>());
            for one in &all {
                assert_ne!(*one, last, "{count} files, round {round}");
                last = *one;
            }
            seen.push(all);
        }
        seen.dedup();
        assert!(count < 3 || seen.len() > 10, "always the same order of {count}");
    }
}
