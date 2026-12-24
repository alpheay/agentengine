//! Draw effects from birth to death, eight pictures each:
//! `cargo run -p agentengine-particles --example sheets -- FOLDER [fire smoke my_effects/geyser.toml]`
#[path = "../tests/common/mod.rs"]
mod common;
use agentengine_core::{Result, Vec3};
use agentengine_particles::{Emitter, Particles};
use agentengine_testkit::Image;
use agentengine_world::{Transform, World};
use common::Stage;

/// How far away the camera is, how high it looks, and the seconds of the eight pictures. An effect with a loop is
/// stopped after the fifth.
const SHOTS: &[(&str, f32, f32, f32)] = &[
    ("fire", 2.9, 0.75, 4.),
    ("smoke", 10., 3., 9.),
    ("sparks", 3.5, 0.7, 1.4),
    ("explosion", 10., 1.8, 3.),
    ("dust", 5., 0.7, 3.),
    ("rain", 14., 3., 3.),
    ("snow", 14., 3., 8.),
    ("magic", 2.8, 0.95, 3.),
    ("muzzle_flash", 1.5, 0.6, 0.18),
    ("blood", 2.4, 0.45, 1.6),
    ("splash", 3., 0.5, 1.2),
    ("leaves", 7., 1.7, 9.),
    ("confetti", 7., 1.6, 5.),
    ("healing", 4., 1., 3.),
    ("exhaust", 5., 0.6, 1.),
    ("waterfall_mist", 9., 1.4, 7.),
];
const TICKS: f32 = 60.;

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().unwrap_or_else(|| "sheets".into());
    std::fs::create_dir_all(&folder).expect("a folder for the pictures");
    let names: Vec<_> = arguments.collect();
    let mut stage = Stage::new([400, 400], 4)?;
    stage.sun(1.);
    stage.view.environment.ambient_energy = 0.35;
    stage.block([0., -0.5, 0.], [60., 1., 60.], [0.22, 0.23, 0.25, 1.])?;
    stage.block([-1.1, 0.3, -1.3], [0.6, 0.6, 0.6], [0.5, 0.35, 0.25, 1.])?;
    let mut particles = Particles::new(&stage.gpu, TICKS as u32)?;
    particles.for_scene(&stage.gpu, &stage.renderer, 4)?;
    let all: Vec<_> = particles.names().map(String::from).collect();
    for name in if names.is_empty() { all } else { names } {
        let file = std::path::Path::new(&name);
        let name = file.file_stem().expect("a name").to_string_lossy().to_string();
        if file.is_file() {
            let text = std::fs::read_to_string(file).expect("an effect");
            if let Err(faults) = particles.read(&name, &file.display().to_string(), &text) {
                faults.iter().for_each(|fault| eprintln!("{fault}"));
                std::process::exit(1);
            }
        }
        let shot = SHOTS.iter().find(|shot| shot.0 == name).unwrap_or(&("", 6., 1., 3.));
        let (_, away, height, seconds) = *shot;
        // What flies along Z is seen from the side.
        let side = ["muzzle_flash", "exhaust", "blood"].contains(&name.as_str());
        let from =
            if side { [away, height + away * 0.1, away * 0.3] } else { [away * 0.25, height + away * 0.18, away] };
        let along = match name.as_str() {
            "exhaust" => 1.6,
            "muzzle_flash" | "blood" => -0.35,
            _ => 0.,
        };
        stage.look([from[0], from[1], from[2] + along], [0., height, along]);
        let looped = particles.effect(&name).is_some_and(|e| e.r#loop);
        let mut world = World::new();
        let emitter = world.spawn("emitter");
        world.insert(emitter, Transform::at(Vec3::new(0., start(&name), 0.)));
        world.insert(emitter, Emitter::new(&name, 0));
        let mut images: Vec<Image> = Vec::new();
        for i in 0..8 {
            let tick = ((i as f32 + if i == 0 { 0.25 } else { 0. }) * seconds / 7. * TICKS).round().max(1.) as u64;
            if looped && i == 5 {
                let stop = (4. * seconds / 7. * TICKS) as u64;
                world.get_mut::<Emitter>(emitter).expect("it is there").stop(stop);
            }
            particles.follow(&world, tick);
            images.push(stage.draw(&mut particles)?);
            if i == 3 {
                for report in particles.report(&stage.gpu)? {
                    println!("{report}");
                }
            }
        }
        Image::contact_sheet(&images, 4)?.write_png(format!("{folder}/{name}.png"))?;
        particles.clear();
    }
    Ok(())
}
fn start(name: &str) -> f32 {
    match name {
        "muzzle_flash" | "exhaust" | "magic" | "blood" => 0.6,
        "explosion" => 0.4,
        "rain" | "snow" => 0.,
        "leaves" => 3.,
        _ => 0.02,
    }
}
