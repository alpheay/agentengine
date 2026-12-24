//! Particle effects: what the state does for them, and the part of a picture.
use crate::game::Spot;
use crate::library::Library;
use agentengine_core::{Fault, Result, Tick, Vec3};
use agentengine_gpu::Gpu;
use agentengine_particles::{self as particles, Emitter, Emitters, Particles};
use agentengine_reflect::closest;
use agentengine_render::Renderer;
use agentengine_world::{Entity, Transform, Transform2, World};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

/// Where the effects of a game are, below `assets`.
pub const FOLDER: &str = "effects";
/// Particles that are older than this many ticks and not in a picture yet are forgotten.
const KEPT: u64 = 600;

pub fn play(world: &mut World, name: &str, at: Spot, tick: u64) -> Entity {
    match at {
        Spot::Space(at) => particles::play(world, name, at, tick),
        Spot::Flat(at) => {
            let entity = particles::play(world, name, Vec3::ZERO, tick);
            world.remove::<Transform>(entity);
            world.insert(entity, Transform2::at(at));
            entity
        }
    }
}

/// What the emitters did in the last ticks. Particles depend on where their emitter was, so a picture that is taken
/// after a hundred ticks without one has to know the way. It is not a part of the state: after a jump the particles
/// are as if everything had always been where it is.
#[derive(Default)]
pub struct Trail {
    /// From the first to the last tick nothing has changed.
    kept: VecDeque<(u64, u64, Emitters)>,
    /// Another one is another history. No two sessions of a program have the same.
    epoch: u64,
}

fn next_epoch() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Trail {
    /// After a jump to another state.
    pub fn begin(&mut self, world: Option<&World>, tick: Tick) {
        self.kept.clear();
        self.epoch = next_epoch();
        self.keep(world, tick);
    }
    /// For a copy of the game that goes its own way.
    pub fn branch(&self) -> Self {
        Self { kept: self.kept.clone(), epoch: next_epoch() }
    }
    /// After each tick, or a change between two.
    pub fn keep(&mut self, world: Option<&World>, tick: Tick) {
        let Some(world) = world else { return };
        let nothing = world.first::<Emitter>().is_none();
        if nothing && self.kept.back().is_none_or(|(.., last)| last.is_empty()) && self.kept.len() < 2 {
            self.kept.clear();
            return;
        }
        let now = Emitters::of(world);
        let tick = tick.0;
        while self.kept.front().is_some_and(|(_, last, _)| last + KEPT < tick) {
            self.kept.pop_front();
        }
        match self.kept.back_mut() {
            Some((_, last, same)) if *same == now => *last = tick,
            // Something was changed between two ticks, so what was drawn of this one is wrong.
            Some((first, last, same)) if *last == tick => {
                self.epoch = next_epoch();
                if first == last {
                    *same = now;
                } else {
                    *last -= 1;
                    self.kept.push_back((tick, tick, now));
                }
            }
            _ => self.kept.push_back((tick, tick, now)),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }
}

/// What is wrong in the files, also of those that nothing shows yet.
pub fn mistakes(library: &Library) -> Vec<Fault> {
    match library.texts(FOLDER) {
        Ok(files) => files
            .into_iter()
            .filter_map(|(_, path, text)| particles::read(&format!("assets/{path}"), &text).err())
            .flatten()
            .collect(),
        Err(fault) => vec![fault],
    }
}

/// Emitters whose effect does not exist, for somebody who takes no picture.
pub fn problems(world: &World, library: &Library) -> Vec<Fault> {
    let mut names: Option<Vec<String>> = None;
    let mut faults = Vec::new();
    for (entity, emitter) in world.all::<Emitter>() {
        if particles::source(&emitter.effect).is_some() {
            continue;
        }
        let names = names.get_or_insert_with(|| {
            let own = library.texts(FOLDER).unwrap_or_default().into_iter().map(|(name, ..)| name);
            own.chain(particles::names().map(str::to_owned)).collect()
        });
        if !names.contains(&emitter.effect) {
            faults.push(
                Fault::new(format!(
                    "`{}` shows `{}`, and there is no such effect",
                    world.label(entity),
                    emitter.effect
                ))
                .fix(closest(&emitter.effect, names.iter().map(String::as_str))),
            );
        }
    }
    faults
}

/// The particles on the graphics card. Nothing is made before the first emitter.
#[derive(Default)]
pub struct Effects {
    pub particles: Option<Particles>,
    /// Whether some are in a flat world.
    pub flat: bool,
    epoch: u64,
    reached: u64,
    /// Of the files.
    version: Option<u32>,
}

impl Effects {
    /// Bring the particles to the moment of a picture. How they are depends on what is kept and not on what was drawn
    /// before.
    pub fn follow(&mut self, gpu: &Gpu, trail: &Trail, library: &Library, weight: f64) -> Result<()> {
        if trail.is_empty() {
            self.flat = false;
            if let Some(particles) = &mut self.particles {
                particles.clear();
                self.epoch = 0;
            }
            return Ok(());
        }
        let particles = match &mut self.particles {
            Some(particles) => particles,
            None => self.particles.insert(Particles::new(gpu, Tick::RATE)?),
        };
        if self.version != Some(library.version()) {
            self.version = Some(library.version());
            for (name, path, text) in library.texts(FOLDER)? {
                if let Err(faults) = particles.read(&name, &format!("assets/{path}"), &text) {
                    faults.into_iter().for_each(|fault| library.fault(fault));
                }
            }
        }
        let last = trail.kept.back().map_or(0, |(_, last, _)| *last);
        // Tick 0 is one that can be drawn too.
        let mut next = self.reached + 1;
        if self.epoch != trail.epoch || last < self.reached {
            particles.clear();
            self.epoch = trail.epoch;
            next = 0;
        }
        let from = next;
        for (first, last, emitters) in trail.kept.iter().filter(|(_, last, _)| *last >= from) {
            for tick in [*first, *last] {
                if tick >= next {
                    particles.follow_emitters(emitters, tick);
                    next = tick + 1;
                }
            }
        }
        self.reached = last;
        self.flat = trail.kept.iter().any(|(_, _, emitters)| emitters.any_flat());
        particles.set_weight(weight as f32);
        particles.problems().into_iter().for_each(|fault| library.fault(fault));
        Ok(())
    }

    /// For a scene. `None` if there are no particles.
    pub fn scene(&mut self, gpu: &Gpu, renderer: &Renderer, samples: u32) -> Result<Option<&mut Particles>> {
        let Some(particles) = self.particles.as_mut().filter(|_| self.epoch != 0) else { return Ok(None) };
        particles.for_scene(gpu, renderer, samples)?;
        Ok(Some(particles))
    }
}
