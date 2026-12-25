//! A large fight, for measuring and looking: 20 fires, 40 columns of smoke, 10 explosions and sparks at 1920x1080.
//! Each time is one of the best, because other programs use the graphics card too.
//! `cargo run --release -p agentengine-particles --example fight -- FOLDER`
#[path = "../tests/common/mod.rs"]
mod common;
use agentengine_core::{Result, Vec3};
use agentengine_particles::{Emitter, Particles, play};
use agentengine_testkit::Image;
use agentengine_world::{Transform, World};
use common::Stage;
use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;

const SIZE: [u32; 2] = [1920, 1080];
const PICTURES: u64 = 60;
const ROUNDS: usize = 4;

fn fight(first: u64) -> World {
    let mut world = World::new();
    let mut add = |name: &str, at: Vec3, seed: u32| {
        let entity = world.spawn(name);
        world.insert(entity, Transform::at(at));
        world.insert(entity, Emitter { seed, ..Emitter::new(name, 0) });
    };
    let place = |i: u64, wide: f32, turn: u64| {
        let (x, z) = ((i * turn % 41) as f32 / 40. - 0.5, (i * 17 % 23) as f32 / 22.);
        Vec3::new(x * wide, 0., 4. - z * 18.)
    };
    (0..20).for_each(|i| add("fire", place(i, 26., 13), i as u32));
    (0..40).for_each(|i| add("smoke", place(i + 3, 34., 19), 100 + i as u32));
    for i in 0..10 {
        play(&mut world, "explosion", place(i + 7, 20., 29) + Vec3::new(0., 1., 0.), first + i * 7 - 50);
    }
    for i in 0..12 {
        play(&mut world, "sparks", place(i + 11, 18., 23) + Vec3::new(0., 1.5, 0.), first + i * 6 - 20);
    }
    world
}

/// The scene and its particles, in full or with halves.
struct Side {
    stage: Stage,
    particles: Particles,
    /// The best time of a picture so far, when the graphics card has no pause.
    best: f64,
    passes: BTreeMap<&'static str, Vec<f64>>,
}
impl Side {
    fn new(samples: u32, halves: bool) -> Result<Self> {
        let mut stage = Stage::new(SIZE, samples)?;
        stage.sun(1.);
        stage.block([0., -0.5, 0.], [80., 1., 80.], [0.3, 0.3, 0.3, 1.])?;
        for i in 0..14 {
            let x = i as f32 * 2.6 - 17.;
            stage.block([x, 1., -(i as f32 * 5. % 14.)], [0.4, 2. + i as f32 % 3., 0.4], [0.5, 0.45, 0.4, 1.])?;
        }
        stage.look([0., 2.6, 13.], [0., 2.2, 0.]);
        let mut particles = Particles::new(&stage.gpu, 60)?;
        particles.set_halves(halves);
        particles.for_scene(&stage.gpu, &stage.renderer, samples)?;
        Ok(Self { stage, particles, best: f64::INFINITY, passes: BTreeMap::new() })
    }
    fn round(&mut self, world: &World) -> Result<Image> {
        let Self { stage, particles, .. } = self;
        particles.seek(world, 400);
        stage.draw(particles)?;
        let mut waiting = VecDeque::new();
        let begin = Instant::now();
        for tick in 401..=400 + PICTURES {
            let begin = Instant::now();
            particles.follow(world, tick);
            particles.update(&stage.gpu)?;
            stage.renderer.record_with(&stage.gpu, &mut stage.graph, &stage.scene, &stage.view, particles)?;
            waiting.push_back(stage.graph.submit(&stage.gpu)?);
            self.passes.entry("on the processor").or_default().push(begin.elapsed().as_secs_f64() * 1000.);
            if waiting.len() > 2 {
                let frame = waiting.pop_front().expect("it has three");
                let timings = frame.wait(&stage.gpu)?;
                let mut sums = BTreeMap::new();
                for ((pass, _), ms) in timings.iter().flat_map(|t| t.passes.iter().zip(&t.own_ms)) {
                    *sums.entry(*pass).or_insert(0.) += ms;
                }
                sums.into_iter().for_each(|(pass, ms)| self.passes.entry(pass).or_default().push(ms));
            }
        }
        for frame in waiting {
            frame.wait(&stage.gpu)?;
        }
        self.best = self.best.min(begin.elapsed().as_secs_f64() * 1000. / PICTURES as f64);
        stage.draw(particles)
    }
}

fn main() -> Result<()> {
    let folder = std::env::args().nth(1);
    let world = fight(400);
    for samples in [4, 1] {
        let mut sides = [Side::new(samples, false)?, Side::new(samples, true)?];
        let mut pictures = Vec::new();
        // One after the other, because other programs use the graphics card too.
        for _ in 0..ROUNDS {
            pictures = sides.iter_mut().map(|side| side.round(&world)).collect::<Result<_>>()?;
        }
        for (side, name) in sides.iter_mut().zip(["in full", "with halves"]) {
            println!("{samples} samples, {name}: {:.2} ms from picture to picture", side.best);
            for (pass, times) in &mut side.passes {
                times.sort_by(f64::total_cmp);
                println!("  {pass}: {:.2} ms", times[times.len() / 20]);
            }
        }
        let apart: Vec<u8> = pictures[0].rgba.iter().zip(&pictures[1].rgba).map(|(a, b)| a.abs_diff(*b)).collect();
        let more = |than: u8| apart.iter().filter(|d| **d > than).count() as f64 / apart.len() as f64 * 100.;
        let mean = apart.iter().map(|d| f64::from(*d)).sum::<f64>() / apart.len() as f64;
        let most = apart.iter().max().unwrap_or(&0);
        println!("apart: {mean:.3} on average, {most} at most, {:.3}% over 8, {:.4}% over 24", more(8), more(24));
        if let Some(folder) = &folder {
            for (picture, name) in pictures.iter().zip(["full", "halves"]) {
                picture.write_png(std::path::Path::new(folder).join(format!("fight-{samples}-{name}.png")))?;
            }
        }
        let mut sums = BTreeMap::<String, [f32; 3]>::new();
        for r in sides[0].particles.report(&sides[0].stage.gpu)?.iter().filter(|_| samples == 4) {
            let sum = sums.entry(format!("{}.{}", r.effect, r.emitter)).or_default();
            *sum = [sum[0] + r.in_picture as f32, sum[1] + r.coverage * r.overdraw, sum[2] + 1.];
        }
        for (name, [count, layers, emitters]) in sums {
            println!("  {name}: {emitters} emitters, {count} particles, {layers:.2} layers over the whole picture");
        }
    }
    Ok(())
}
