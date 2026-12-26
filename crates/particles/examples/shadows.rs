//! Effects under a low sun and beside a lamp from two cameras, each without and with their shadow, and what it costs:
//! `cargo run --release -p agentengine-particles --example shadows -- FOLDER [smoke fire leaves sparks]`
//!
//! The upper row of a sheet is the sun, the lower one the lamp. A second and a third sheet show how the shadow goes on
//! over some ticks, and that it stands still while only the camera moves.
#[path = "../tests/common/mod.rs"]
mod common;
use agentengine_core::{Basis, Color, Result, Transform3D, Vec3};
use agentengine_particles::{Emitter, Particles, read, source};
use agentengine_render::{Directional, LampShadow, Light, Node, Quality, Shadows};
use agentengine_testkit::Image;
use agentengine_world::{Transform, World};
use common::Stage;
use std::path::Path;

const TICK: u64 = 300;
const PAIRS: u64 = 210;
/// The part of the light that they take, how high they begin, and how far away the camera is.
const EFFECTS: &[(&str, f32, f32, f32)] =
    &[("smoke", 0.8, 0., 11.), ("fire", 0.8, 0., 5.), ("leaves", 1., 3., 9.), ("sparks", 1., 1.2, 5.)];
const LIGHTS: [&str; 2] = ["the sun", "a lamp"];

fn stage(size: [u32; 2], samples: u32, light: &str, away: f32) -> Result<Stage> {
    let mut stage = Stage::new(size, samples)?;
    // As a game has it.
    let quality = Quality { size, samples, shadow_size: 4096, ..Default::default() };
    stage.renderer.set_quality(quality);
    let environment = &mut stage.view.environment;
    environment.background = Color::from([0.35, 0.42, 0.5, 1.]);
    environment.ambient_energy = 0.35;
    if light == LIGHTS[0] {
        let pose = Transform3D::IDENTITY.looking_at(Vec3::new(1., -0.6, -0.25), Vec3::UP);
        environment.sun = Some(Directional {
            pose: pose.into(),
            energy: 1.2,
            color: Color::rgb(1., 0.86, 0.68),
            ..Default::default()
        });
        environment.shadows = Some(Shadows { distance: 60., normal_bias: 5., ..Default::default() });
    } else {
        environment.background = Color::from([0.03, 0.035, 0.05, 1.]);
        environment.ambient_energy = 0.12;
        let near = away * 0.22;
        let at = Transform3D::new(Basis::IDENTITY, Vec3::new(-near, near * 0.9, near * 0.4));
        let lamp =
            Light { color: Color::rgb(1., 0.82, 0.6), energy: 3.5, range: f64::from(away) * 1.6, ..Default::default() };
        stage.scene.add(Node::from(lamp).at(at).casts(LampShadow { near: 0.1, ..Default::default() }));
    }
    stage.block([0., -0.5, 0.], [80., 1., 80.], [0.55, 0.53, 0.5, 1.])?;
    // A wall and some boxes: they show that the shadow bends, and that it goes together with one of solid things.
    stage.block([away * 0.45, away * 0.14, -away * 0.1], [0.2, away * 0.28, away * 0.6], [0.6, 0.55, 0.5, 1.])?;
    stage.block([away * 0.1, 0.2, away * 0.2], [0.4; 3], [0.5, 0.35, 0.25, 1.])?;
    stage.block([away * 0.25, 0.3, away * 0.02], [0.6; 3], [0.35, 0.4, 0.5, 1.])?;
    Ok(stage)
}
fn look(stage: &mut Stage, away: f32, camera: usize) {
    let (from, to) = [([0.1, 0.32, 1.], [0.12, 0.12, 0.]), ([-0.75, 0.55, 0.45], [0.18, 0.02, 0.])][camera];
    stage.look(from.map(|v| v * away), to.map(|v| v * away));
}
fn particles(stage: &Stage, samples: u32, name: &str, shadow: Option<f32>) -> Result<Particles> {
    let mut particles = Particles::new(&stage.gpu, 60)?;
    let mut text = source(name).expect("one of the library").to_string();
    if let Some(shadow) = shadow {
        // What shines casts none.
        text = text.replace("\nlifetime", &format!("\nshadow = {shadow}\nlifetime"));
        let mut effect = read(name, &text).map_err(|mut faults| faults.remove(0))?;
        for (emitter, source) in &mut effect.emitters {
            if ["glow", "flames", "core", "flash"].contains(&emitter.as_str()) {
                source.shadow = 0.;
            }
        }
        particles.add("it", effect);
    } else {
        particles.add("it", read(name, &text).map_err(|mut faults| faults.remove(0))?);
    }
    particles.for_scene(&stage.gpu, &stage.renderer, samples)?;
    Ok(particles)
}
fn world(height: f32, name: &str) -> (World, u64) {
    let mut world = World::new();
    let entity = world.spawn("it");
    world.insert(entity, Transform::at(Vec3::new(0., height, 0.)));
    let since = if name == "sparks" { TICK - 25 } else { 0 };
    world.insert(entity, Emitter::new("it", since));
    (world, TICK)
}
/// Milliseconds of the best tenth of many pictures at 1920x1080 with 4 samples: the graphics card without the shadow, how
/// much longer it takes with it, how long the maps take, and how much longer the processor takes. One picture of each kind
/// comes after the other, because the graphics card changes its clock and other programs use it too.
fn measure(name: &str, light: &str, away: f32, height: f32, shadow: f32) -> Result<[f64; 4]> {
    let side = |shadow: Option<f32>| -> Result<_> {
        let mut stage = stage([1920, 1080], 4, light, away)?;
        stage.view.environment.guest_shadows = shadow.is_some();
        look(&mut stage, away, 0);
        let particles = particles(&stage, 4, name, shadow)?;
        Ok((stage, particles))
    };
    let mut sides = [side(None)?, side(Some(shadow))?];
    let (world, tick) = world(height, name);
    let mut all = [const { [const { Vec::new() }; 3] }; 2];
    for i in 0..PAIRS {
        for n in [i % 2, 1 - i % 2] {
            let (stage, particles) = &mut sides[n as usize];
            // Sparks are over soon, so all pictures are of the same moments.
            particles.seek(&world, tick + i % 5);
            particles.update(&stage.gpu)?;
            let begin = std::time::Instant::now();
            stage.renderer.record_with(&stage.gpu, &mut stage.graph, &stage.scene, &stage.view, particles)?;
            let frame = stage.graph.submit(&stage.gpu)?;
            let processor = begin.elapsed().as_secs_f64() * 1000.;
            let Some(timings) = frame.wait(&stage.gpu)? else { continue };
            let maps = timings.passes.iter().filter(|p| p.0.starts_with("smoke before")).map(|p| p.1).sum();
            // The first ones make buffers and pipelines.
            if i >= 10 {
                all[n as usize].iter_mut().zip([timings.span_ms, maps, processor]).for_each(|(all, ms)| all.push(ms));
            }
        }
    }
    let best = |mut times: Vec<f64>| {
        times.sort_by(f64::total_cmp);
        times[times.len() / 10]
    };
    let [[without, _, own], [with, maps, processor]] = all.map(|side| side.map(best));
    Ok([without, with - without, maps, processor - own])
}

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().unwrap_or_else(|| "sheets".into());
    std::fs::create_dir_all(&folder).expect("a folder for the pictures");
    let wanted: Vec<_> = arguments.collect();
    let file = |name: String| Path::new(&folder).join(name);
    println!("| effect | light | picture | its shadow | the maps of it | processor |\n|---|---|---|---|---|---|");
    for (name, part, height, away) in
        EFFECTS.iter().copied().filter(|(name, ..)| wanted.is_empty() || wanted.iter().any(|w| w == name))
    {
        let (mut sheet, mut ticks, mut moves) = (Vec::new(), Vec::new(), Vec::new());
        for light in LIGHTS {
            let mut stage = stage([480, 360], 4, light, away)?;
            let (world, tick) = world(height, name);
            let mut pair = [particles(&stage, 4, name, None)?, particles(&stage, 4, name, Some(part))?];
            for camera in 0..2 {
                look(&mut stage, away, camera);
                for (i, particles) in pair.iter_mut().enumerate() {
                    stage.view.environment.guest_shadows = i == 1;
                    particles.seek(&world, tick);
                    sheet.push(stage.draw(particles)?);
                }
            }
            let [_, shaded] = &mut pair;
            for i in 0..4 {
                shaded.follow(&world, tick + i * 4);
                ticks.push(stage.draw(shaded)?);
            }
            shaded.seek(&world, tick);
            let camera = stage.view.camera;
            for i in 0..4 {
                stage.view.camera.origin[0] = camera.origin[0] + f64::from(i) * 0.037;
                moves.push(stage.draw(shaded)?);
            }
            let [picture, more, maps, processor] = measure(name, light, away, height, part)?;
            println!("| {name} | {light} | {picture:.2} ms | {more:+.2} ms | {maps:.2} ms | {processor:+.2} ms |");
        }
        for (images, end) in [(&sheet, ""), (&ticks, "-ticks"), (&moves, "-moves")] {
            Image::contact_sheet(images, 4)?.write_png(file(format!("{name}{end}.png")))?;
        }
    }
    Ok(())
}
