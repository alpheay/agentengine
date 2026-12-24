//! How long flat worlds take at 1920 x 1080: `cargo run --release -p agentengine-sprite --example sprite_times`.
use agentengine_core::{Color, Vec2};
use agentengine_gpu::{Gpu, Graph, texture};
use agentengine_sprite::*;
use agentengine_world::{Entity, Transform2, World};
use std::time::Instant;
use wgpu::{Extent3d, TextureFormat, TextureUsages};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const SIZE: [u32; 2] = [1920, 1080];
const FRAMES: usize = 90;

struct Bench {
    gpu: Gpu,
    renderer: SpriteRenderer,
    graph: Graph,
    target: wgpu::TextureView,
}

impl Bench {
    /// Draw many frames and print the time in the middle of all, and the one of the slowest of 20.
    fn run(&mut self, name: &str, world: &mut World, art: &Art, mut step: impl FnMut(&mut World, usize)) -> Check {
        let first = Instant::now();
        self.renderer.draw(&self.gpu, &mut self.graph, &Shot::new(world, art, SIZE), &self.target)?;
        self.graph.submit(&self.gpu)?.wait(&self.gpu)?;
        let first = first.elapsed().as_secs_f64() * 1e3;
        let (mut cpu, mut card, mut drawn) = (Vec::new(), Vec::new(), Drawn::default());
        let mut passes = Vec::new();
        for frame in 0..FRAMES {
            step(world, frame);
            let start = Instant::now();
            drawn = self.renderer.draw(&self.gpu, &mut self.graph, &Shot::new(world, art, SIZE), &self.target)?;
            let sent = self.graph.submit(&self.gpu)?;
            cpu.push(start.elapsed().as_secs_f64() * 1e3);
            if let Some(times) = sent.wait(&self.gpu)? {
                card.push(times.span_ms);
                passes = times.passes;
            }
        }
        let at = |list: &mut Vec<f64>, part: f64| {
            list.sort_by(f64::total_cmp);
            list.get(((list.len() as f64 - 1.) * part) as usize).copied().unwrap_or(f64::NAN)
        };
        println!(
            "{name:34} CPU {:6.2} ({:6.2})  GPU {:6.2} ({:6.2})  first {first:6.1} ms  {:7} quads {:4} batches {:3} lamps",
            at(&mut cpu, 0.5),
            at(&mut cpu, 0.95),
            at(&mut card, 0.5),
            at(&mut card, 0.95),
            drawn.quads,
            drawn.batches,
            drawn.lamps,
        );
        if passes.len() > 1 {
            let passes: Vec<_> = passes.iter().map(|(name, ms)| format!("{name} {ms:.2}")).collect();
            println!("{:34} {}", "", passes.join(", "));
        }
        Ok(())
    }
}

fn any(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*seed >> 8) as f32 / 16_777_216.
}
fn camera(world: &mut World, height: f32) -> Entity {
    let camera = world.spawn("camera");
    world
        .with(camera, Transform2::default())
        .with(camera, Camera2 { background: Color::BLACK, ..Camera2::new(height) });
    camera
}

fn main() -> Check {
    let gpu = Gpu::headless()?;
    let start = Instant::now();
    let renderer = SpriteRenderer::new(&gpu, TextureFormat::Rgba8Unorm)?;
    println!("all pipelines in {:.0} ms", start.elapsed().as_secs_f64() * 1e3);
    let extent = Extent3d { width: SIZE[0], height: SIZE[1], depth_or_array_layers: 1 };
    let target =
        texture(&gpu.device, "measure", extent, TextureFormat::Rgba8Unorm, 1, TextureUsages::RENDER_ATTACHMENT);
    let target = target.create_view(&Default::default());
    let graph = Graph::new(&gpu, 16)?;
    let mut bench = Bench { gpu, renderer, graph, target };

    let art = Art::default();
    let mut seed = 7;
    for i in 0..16 {
        let round = Image::from_fn(64, 16, |x, y| {
            let far = ((x % 16) as f32 - 7.5).hypot(y as f32 - 7.5);
            let color = Color::new(any(&mut seed), any(&mut seed), 0.5 + 0.03 * i as f32, 1.);
            if far < 5. + (x / 16) as f32 { color } else { Color::TRANSPARENT }
        });
        art.insert(&format!("ball{i}"), round, Sheet::grid(16, 16).clip("roll", 0..4, 12.))?;
    }
    for count in [10_000, 100_000, 500_000] {
        let mut world = World::new();
        camera(&mut world, 60.);
        let balls: Vec<(Entity, Vec2)> = (0..count)
            .map(|i| {
                let place = Vec2::new((any(&mut seed) - 0.5) * 106., (any(&mut seed) - 0.5) * 60.);
                let ball = world.spawn_unnamed();
                let sprite = Sprite::new(format!("ball{}", i % 16)).frame(i % 4).layer((i % 3) as i32);
                world.with(ball, Transform2::at(place)).with(ball, sprite);
                (ball, place)
            })
            .collect();
        bench.run(&format!("{count} moving sprites"), &mut world, &art, |world, frame| {
            let way = Vec2::new((frame as f32 * 0.1).sin(), (frame as f32 * 0.1).cos());
            for (ball, place) in &balls {
                if let Some(at) = world.get_mut::<Transform2>(*ball) {
                    at.position = *place + way;
                }
            }
        })?;
    }

    let tiles = Image::from_fn(128, 128, |x, y| {
        let edge = if x % 16 == 0 || y % 16 == 0 { 0.7 } else { 1. };
        Color::new(0.4 * edge, (0.3 + (x / 16) as f32 * 0.05) * edge, (0.3 + (y / 16) as f32 * 0.05) * edge, 1.)
    });
    let sheet = Sheet::grid(16, 16).terrain("wall", TerrainKind::Sides, 0..16, &["solid"]).tag("solid", "60-63");
    art.insert("tiles", tiles, sheet)?;
    for (name, height) in [("map of 1000 x 1000, 34 rows", 34.), ("map of 1000 x 1000, all of it", 1000.)] {
        let mut world = World::new();
        let eye = camera(&mut world, height);
        let mut map = Tilemap::new("tiles");
        for y in 0..1000 {
            for x in 0..1000 {
                map.set(0, [x - 500, y - 500], (any(&mut seed) * 60.) as u32);
            }
        }
        let ground = world.spawn("ground");
        world.with(ground, Transform2::default()).with(ground, map);
        bench.run(name, &mut world, &art, |world, frame| {
            world.with(eye, Transform2::at(Vec2::new(frame as f32 * 0.37, 0.)));
        })?;
        bench.run("  and one tile changed each frame", &mut world, &art, |world, frame| {
            if let Some(map) = world.get_mut::<Tilemap>(ground) {
                map.set(0, [frame as i32 % 40, 3], (frame % 60) as u32);
            }
        })?;
    }

    for (name, shadows) in [("100 lamps", false), ("100 lamps with shadows", true)] {
        let mut world = World::new();
        camera(&mut world, 34.);
        let mut map = Tilemap::new("tiles");
        map.fill(0, [-40, -25, 80, 50], 20);
        for _ in 0..150 {
            let at = [(any(&mut seed) * 70.) as i32 - 35, (any(&mut seed) * 40.) as i32 - 20];
            map.fill(1, [at[0], at[1], 1 + (any(&mut seed) * 3.) as i32, 1], "wall");
        }
        let ground = world.spawn("ground");
        world.with(ground, Transform2::default()).with(ground, map);
        let mut lamps = Vec::new();
        for _ in 0..100 {
            let lamp = world.spawn_unnamed();
            let place = Vec2::new((any(&mut seed) - 0.5) * 58., (any(&mut seed) - 0.5) * 32.);
            let color = Color::new(any(&mut seed), any(&mut seed), any(&mut seed), 1.);
            world.with(lamp, Transform2::at(place)).with(lamp, Light2 { shadows, ..Light2::point(7., color) });
            lamps.push((lamp, place));
        }
        for _ in 0..200 {
            let crate_ = world.spawn_unnamed();
            let place = Vec2::new((any(&mut seed) - 0.5) * 58., (any(&mut seed) - 0.5) * 32.);
            world.with(crate_, Transform2::at(place)).with(crate_, Sprite::new("ball3"));
            world.with(crate_, Occluder2::new(Form::Circle { radius: 0.4 }));
        }
        bench.run(name, &mut world, &art, |world, frame| {
            let way = Vec2::new((frame as f32 * 0.1).sin(), (frame as f32 * 0.1).cos());
            for (lamp, place) in &lamps {
                world.with(*lamp, Transform2::at(*place + way));
            }
        })?;
        if shadows && let Some(path) = std::env::args().nth(1) {
            let image = bench.renderer.picture(&bench.gpu, &Shot::new(&world, &art, SIZE))?;
            agentengine_testkit::Image { width: image.width, height: image.height, rgba: image.rgba }
                .write_png(path)?;
        }
    }
    Ok(())
}
