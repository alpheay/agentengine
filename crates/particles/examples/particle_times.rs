//! How long particles take on the graphics card at 1920x1080:
//! `cargo run --release -p agentengine-particles --example particle_times`
#[path = "../tests/common/mod.rs"]
mod common;
use agentengine_core::{Result, Vec3};
use agentengine_particles::{Emitter, Particles, play};
use agentengine_world::{Transform, World};
use common::Stage;
use std::time::Instant;

const SIZE: [u32; 2] = [1920, 1080];
const PICTURES: usize = 120;

/// The best quarter ends here. Other programs only ever make something slower.
fn quarter(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all[all.len() / 4]
}
/// Milliseconds of the graphics card for a step, for the order and for the passes that draw, and those of the
/// processor.
fn measure(stage: &mut Stage, particles: &mut Particles, world: &World, tick: u64) -> Result<[f64; 4]> {
    particles.seek(world, tick);
    stage.draw(particles)?;
    let (mut steps, mut orders, mut pictures, mut processor) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 1..=PICTURES as u64 {
        let start = Instant::now();
        particles.follow(world, tick + i);
        particles.update(&stage.gpu)?;
        let mut spent = start.elapsed();
        steps.push(particles.simulation_ms(&stage.gpu)?);
        let start = Instant::now();
        stage.renderer.record_with(&stage.gpu, &mut stage.graph, &stage.scene, &stage.view, particles)?;
        let frame = stage.graph.submit(&stage.gpu)?;
        spent += start.elapsed();
        processor.push(spent.as_secs_f64() * 1000.);
        let passes = frame.wait(&stage.gpu)?.map_or(Vec::new(), |t| t.passes);
        // Other passes run at the same time as these, so only the ones that hold particles count.
        let sum = |names: &[&str]| passes.iter().filter(|p| names.contains(&p.0)).map(|p| p.1).sum();
        orders.push(sum(&["particle order"]));
        pictures.push(sum(&["solid", "transparent"]));
    }
    Ok([steps, orders, pictures, processor].map(quarter))
}

fn main() -> Result<()> {
    let mut stage = Stage::new(SIZE, 4)?;
    println!("{}, {}x{}, 4 samples", stage.gpu.adapter.get_info().name, SIZE[0], SIZE[1]);
    stage.sun(1.);
    stage.block([0., -0.5, 0.], [60., 1., 60.], [0.3, 0.3, 0.3, 1.])?;
    stage.look([0., 6., 24.], [0., 5., 0.]);
    let mut particles = Particles::new(&stage.gpu, 60)?;
    particles.for_scene(&stage.gpu, &stage.renderer, 4)?;
    particles.time_simulation(&stage.gpu, true)?;
    let empty = measure(&mut stage, &mut particles, &World::new(), 1)?;
    println!("the same scene without particles: {:.2} ms, taken off below", empty[2]);
    println!("| particles | blend | one step | order | draw | processor |\n|---|---|---|---|---|---|");
    for count in [10_000, 100_000, 1_000_000] {
        for (blend, name) in [("Add", "add"), ("Alpha", "alpha, sorted")] {
            let text = format!(
                "[emitters.a]\nburst = {count}\nlifetime = 100\nshape = {{ sphere = {{ radius = 5 }} }}\nspeed = [0, 0.4]\n\
                 offset = [0, 5, 0]\nsize = [0.03, 0.06]\ndrag = 0.2\nalpha = 0.3\nblend = \"{blend}\"\n\
                 turbulence = {{ strength = 0.6 }}\ncollide = {{ planes = [{{}}] }}\nsoft = 0"
            );
            particles.read("swarm", "swarm.toml", &text).map_err(|mut faults| faults.remove(0))?;
            let mut world = World::new();
            let entity = world.spawn("swarm");
            world.insert(entity, Transform::default());
            world.insert(entity, Emitter::new("swarm", 0));
            let [step, order, picture, processor] = measure(&mut stage, &mut particles, &world, 30)?;
            let (draw, processor) = (picture - empty[2], processor - empty[3]);
            println!("| {count} | {name} | {step:.2} ms | {order:.2} ms | {draw:.2} ms | {processor:.2} ms |");
        }
    }
    let mut world = World::new();
    let names: Vec<_> = particles.names().filter(|n| *n != "swarm").map(String::from).collect();
    for i in 0..100 {
        let place = Vec3::new((i % 10) as f32 * 2. - 9., 0.1, (i / 10) as f32 * -2.);
        play(&mut world, &names[i % names.len()], place, 0);
    }
    let [step, order, picture, processor] = measure(&mut stage, &mut particles, &world, 5)?;
    let alive = particles.report(&stage.gpu)?.iter().map(|r| r.alive).sum::<u32>();
    let (draw, processor) = (picture - empty[2], processor - empty[3]);
    println!("| {alive} | 100 of the library | {step:.2} ms | {order:.2} ms | {draw:.2} ms | {processor:.2} ms |");
    Ok(())
}
