//! A room and a street at night, lit by lamps that cast shadows and move.
//!
//! Write the pictures, and the report on the lamps in the last one of each scene:
//! `cargo run --release -p agentengine-render --example lamps -- target/lamps`
//!
//! With `--time` it prints the frame times of a hall with up to 256 lamps at 1920x1080 instead.
use agentengine_core::{Color, Fault, Result, Transform3D, Vec2, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::{
    library::{Grade, Standard, Unshaded, cuboid, plane, sphere},
    *,
};
use agentengine_testkit::Image;
use std::{f32::consts::TAU, path::Path, time::Instant};

fn at(x: f32, y: f32, z: f32) -> Transform3D {
    Transform3D { origin: Vec3::new(x, y, z), ..Transform3D::IDENTITY }
}
fn aim(from: Vec3, to: Vec3) -> Transform3D {
    Transform3D { origin: from, ..Transform3D::IDENTITY }.looking_at(to, Vec3::UP)
}
fn paint(r: f64, g: f64, b: f64, roughness: f32) -> Material {
    Material::new(Standard { albedo: Color::rgb(r, g, b), roughness, ..Default::default() })
}
fn shine(r: f64, g: f64, b: f64) -> Material {
    Material::new(Unshaded { albedo: Color::rgb(r, g, b) })
}
/// Numbers without a pattern, the same on every run.
fn noise(i: u32) -> f32 {
    let mixed = (i ^ 0x5bd1_e995).wrapping_mul(2_654_435_761);
    ((mixed ^ mixed >> 15).wrapping_mul(1_597_334_677) >> 8) as f32 / 16_777_216.
}
/// The solid that an outline makes when it turns around the y axis. Each point is a radius and
/// a height, from the bottom to the top on the outside.
fn lathe(outline: &[[f32; 2]]) -> Result<Mesh> {
    const SIDES: u32 = 48;
    let mut s = Surface::default();
    for pair in outline.windows(2) {
        let ([r0, y0], [r1, y1]) = (pair[0], pair[1]);
        let first = s.positions.len() as u32;
        for i in 0..=SIDES {
            let (sin, cos) = (i as f32 / SIDES as f32 * TAU).sin_cos();
            let normal = Vec3::new((y1 - y0) * sin, r0 - r1, (y1 - y0) * cos).normalized();
            for [r, y] in [[r0, y0], [r1, y1]] {
                s.positions.push(Vec3::new(r * sin, y, r * cos));
                s.normals.push(normal);
                s.uv.push(Vec2::ZERO);
            }
        }
        for a in (0..SIDES).map(|i| first + i * 2) {
            s.indices.extend([a, a + 1, a + 3, a, a + 3, a + 2]);
        }
    }
    Mesh::single(s)
}

type Step = Box<dyn FnMut(&mut Scene, f32)>;
struct Stage {
    scene: Scene,
    environment: Environment,
    /// A name for the pictures, and from where to where the camera looks.
    cameras: Vec<(&'static str, Vec3, Vec3)>,
    step: Step,
}

/// Four by five metres with a table, a cup, a candle that flickers and a lamp that swings.
fn room() -> Result<Stage> {
    let mut scene = Scene::new();
    let mut put = |mesh: Mesh, m: &Material, x, y, z| scene.add(Node::from(mesh).material(m.clone()).at(at(x, y, z)));
    let (wall, wood) = (paint(0.75, 0.72, 0.66, 0.95), paint(0.5, 0.32, 0.2, 0.6));
    let (china, dark) = (paint(0.9, 0.9, 0.88, 0.3), paint(0.12, 0.12, 0.14, 0.5));
    put(plane(Vec2::new(4., 5.))?, &paint(0.45, 0.4, 0.36, 0.8), 0., 0., 0.);
    put(cuboid(Vec3::new(4., 2.6, 0.1))?, &wall, 0., 1.3, -2.55);
    put(cuboid(Vec3::new(0.1, 2.6, 5.))?, &wall, -2.05, 1.3, 0.);
    put(cuboid(Vec3::new(0.1, 2.6, 5.))?, &wall, 2.05, 1.3, 0.);
    put(cuboid(Vec3::new(4., 0.1, 5.))?, &wall, 0., 2.65, 0.);
    put(cuboid(Vec3::new(1.5, 0.04, 0.8))?, &wood, 0., 0.73, -0.8);
    for (x, z) in [(-0.7, -1.15), (0.7, -1.15), (-0.7, -0.45), (0.7, -0.45)] {
        put(cuboid(Vec3::new(0.05, 0.71, 0.05))?, &wood, x, 0.355, z);
    }
    for (x, z) in [(-1.1, -0.7), (1.1, -0.9)] {
        put(cuboid(Vec3::new(0.42, 0.04, 0.42))?, &wood, x, 0.45, z);
        for (a, b) in [(-0.18, -0.18), (0.18, -0.18), (-0.18, 0.18), (0.18, 0.18)] {
            put(cuboid(Vec3::new(0.035, 0.43, 0.035))?, &wood, x + a, 0.215, z + b);
        }
        for y in [0.65, 0.8, 0.95] {
            put(cuboid(Vec3::new(0.02, 0.05, 0.38))?, &wood, x + 0.2 * x.signum(), y, z);
        }
    }
    let cup = [[0., 0.], [0.028, 0.], [0.036, 0.03], [0.04, 0.09], [0.037, 0.09], [0.033, 0.03], [0., 0.006]];
    put(lathe(&cup)?, &china, 0.12, 0.75, -0.62);
    put(lathe(&[[0., 0.], [0.05, 0.], [0.08, 0.012], [0.078, 0.015], [0., 0.006]])?, &china, -0.12, 0.75, -0.68);
    put(cuboid(Vec3::new(0.006, 0.004, 0.14))?, &dark, 0.24, 0.752, -0.62);
    put(cuboid(Vec3::new(0.15, 0.03, 0.21))?, &paint(0.3, 0.4, 0.55, 0.8), 0.45, 0.765, -0.75);
    put(lathe(&[[0., 0.], [0.02, 0.], [0.02, 0.11], [0., 0.11]])?, &paint(0.9, 0.86, 0.7, 0.6), -0.32, 0.75, -0.75);
    let flame = put(sphere(0.008, 12)?, &shine(1., 0.8, 0.4), -0.32, 0.875, -0.75);
    let shade = put(lathe(&[[0.17, 0.], [0.05, 0.13], [0.049, 0.13], [0.168, 0.]])?, &dark, 0., 1.75, -0.8);
    let ball = put(sphere(0.12, 24)?, &paint(0.8, 0.25, 0.2, 0.4), 0.9, 0.12, 0.6);
    scene[flame].shadow = Shadow::Off;
    let candle = Light { color: Color::rgb(1., 0.72, 0.4), energy: 0.35, range: 4., ..Default::default() };
    let candle = scene.child(flame, Node::from(candle).casts(LampShadow { near: 0.01, ..Default::default() }))?;
    let cone = Spot { shadow: true, angle: 58., attenuation: 0.7 };
    let bulb =
        Light { color: Color::rgb(1., 0.93, 0.8), energy: 1.6, range: 5., spot: Some(cone), ..Default::default() };
    let down = aim(Vec3::new(0., 0.03, 0.), Vec3::new(0., -1., 0.));
    scene.child(shade, Node::from(bulb).at(down).casts(LampShadow { softness: 0.02, ..Default::default() }))?;
    let step = move |scene: &mut Scene, t: f32| {
        scene[flame].transform.origin =
            Vec3::new(-0.32 + 0.004 * (t * 9.).sin(), 0.875 + 0.003 * (t * 13.).sin(), -0.75);
        if let Content::Light(light) = &mut scene[candle].content {
            light.energy = 0.35 + 0.05 * (t * 11.).sin();
        }
        let swing = 0.25 * (t * 2.).sin();
        scene[shade].transform = Transform3D {
            basis: agentengine_core::Basis::from_axis_angle(Vec3::new(0., 0., 1.), f64::from(swing)),
            origin: Vec3::new(0.85 * swing.sin(), 2.6 - 0.85 * swing.cos(), -0.8),
        };
        scene[ball].transform.origin = Vec3::new(0.9 + 0.5 * (t * 1.3).sin(), 0.12, 0.6);
    };
    Ok(Stage {
        scene,
        environment: Environment { ambient_energy: 0.03, ..Default::default() },
        cameras: vec![
            ("room", Vec3::new(1.2, 1.75, 2.2), Vec3::new(-0.1, 0.65, -0.9)),
            ("cup", Vec3::new(0.35, 1.05, -0.2), Vec3::new(0.0, 0.77, -0.68)),
        ],
        step: Box::new(step),
    })
}

/// A hundred metres of road with lanterns, windows, cars and people.
fn street() -> Result<Stage> {
    let mut scene = Scene::new();
    let mut put =
        |mesh: &Mesh, m: &Material, x, y, z| scene.add(Node::from(mesh.clone()).material(m.clone()).at(at(x, y, z)));
    let (brick, stone) = (paint(0.42, 0.3, 0.26, 0.95), paint(0.45, 0.45, 0.47, 0.9));
    let (iron, glow) = (paint(0.08, 0.09, 0.1, 0.5), shine(1., 0.85, 0.55));
    put(&plane(Vec2::new(9., 120.))?, &paint(0.16, 0.16, 0.18, 0.75), 0., 0., -45.);
    let (walk, house) = (cuboid(Vec3::new(4., 0.15, 120.))?, cuboid(Vec3::new(8., 9., 11.))?);
    let (ledge, window) = (cuboid(Vec3::new(0.5, 0.25, 11.2))?, cuboid(Vec3::new(0.1, 1.5, 1.))?);
    let (post, head) = (lathe(&[[0.1, 0.], [0.09, 0.4], [0.05, 0.5], [0.04, 4.2], [0., 4.2]])?, sphere(0.16, 16)?);
    let (arm, bin) = (cuboid(Vec3::new(1.2, 0.05, 0.05))?, lathe(&[[0.25, 0.], [0.3, 0.9], [0., 0.95]])?);
    let mut lanterns = vec![];
    for side in [-1., 1.] {
        put(&walk, &stone, side * 6.5, 0.075, -45.);
        for i in 0..9 {
            let z = 8. - i as f32 * 12.;
            put(&house, if i % 2 == 0 { &brick } else { &stone }, side * 12.5, 4.5, z);
            put(&ledge, &stone, side * 8.4, 3.2, z);
            for k in 0..3 {
                let lit = noise(i * 7 + k + if side > 0. { 90 } else { 0 }) > 0.6;
                put(&window, if lit { &glow } else { &iron }, side * 8.5, 5., z - 3. + k as f32 * 3.);
            }
            put(&bin, &iron, side * 7.8, 0.15, z + 4.);
        }
        for i in 0..8 {
            let z = 2. - i as f32 * 12. - if side > 0. { 6. } else { 0. };
            put(&post, &iron, side * 5.2, 0.15, z);
            put(&arm, &iron, side * 4.7, 4.3, z);
            lanterns.push(put(&head, &glow, side * 4.2, 4.1, z));
        }
    }
    for (i, bulb) in lanterns.into_iter().enumerate() {
        scene[bulb].shadow = Shadow::Off;
        let light = Light { color: Color::rgb(1., 0.78, 0.5), energy: 3., range: 14., ..Default::default() };
        // Every other lantern has a shade.
        let node = if i % 2 == 0 {
            Node::from(light)
        } else {
            let spot = Some(Spot { shadow: true, angle: 55., attenuation: 0.6 });
            Node::from(Light { spot, energy: 5., ..light }).at(aim(Vec3::ZERO, Vec3::new(0., -1., 0.)))
        };
        scene.child(bulb, node.casts(LampShadow { near: 0.2, ..Default::default() }))?;
    }
    let (body, cabin) = (cuboid(Vec3::new(1.8, 0.6, 4.2))?, cuboid(Vec3::new(1.6, 0.55, 2.))?);
    let wheel = sphere(0.33, 16)?;
    let mut cars = vec![];
    for i in 0..6u32 {
        let paint = paint(noise(i + 5).into(), 0.3, noise(i + 50).into(), 0.3);
        let car = scene.add(Node::from(body.clone()).material(paint.clone()));
        scene.child(car, Node::from(cabin.clone()).material(paint).at(at(0., 0.55, 0.3)))?;
        for (x, z) in [(-0.85, -1.3), (0.85, -1.3), (-0.85, 1.3), (0.85, 1.3)] {
            scene.child(car, Node::from(wheel.clone()).material(iron.clone()).at(at(x, -0.27, z)))?;
        }
        for x in [-0.65, 0.65] {
            let from = Vec3::new(x, 0., -2.15);
            let spot = Some(Spot { shadow: true, angle: 24., attenuation: 1. });
            let light = Light { color: Color::rgb(0.9, 0.95, 1.), energy: 9., range: 26., spot, ..Default::default() };
            scene.child(car, Node::from(light).at(aim(from, from + Vec3::new(0., -0.12, -1.))))?;
        }
        cars.push(car);
    }
    let person = lathe(&[[0.1, 0.], [0.2, 0.7], [0.24, 1.35], [0.08, 1.5], [0.12, 1.65], [0.09, 1.8], [0., 1.83]])?;
    let people: Vec<_> = (0..24u32)
        .map(|i| scene.add(Node::from(person.clone()).material(paint(0.5, 0.35 + 0.3 * f64::from(noise(i)), 0.4, 0.9))))
        .collect();
    let step = move |scene: &mut Scene, t: f32| {
        for (i, &car) in cars.iter().enumerate() {
            let (side, way) = if i % 2 == 0 { (2.1, 1.) } else { (-2.1, -1.) };
            let z = way * (-(i as f32) * 17. * way + 4. - t * 9.);
            let from = Vec3::new(side, 0.6, (z + 100.).rem_euclid(112.) - 100.);
            scene[car].transform = aim(from, from - Vec3::new(0., 0., way));
        }
        for (i, &id) in people.iter().enumerate() {
            let k = i as u32;
            let (side, way) = (if i % 2 == 0 { 1. } else { -1. }, if i % 3 == 0 { 1. } else { -1. });
            let z = (noise(k + 300) * 60. + way * t * 1.4).rem_euclid(60.) - 52.;
            scene[id].transform.origin = Vec3::new(side * (6.2 + noise(k + 400)), 0.15, z);
        }
    };
    let sky = Color::rgb(0.012, 0.016, 0.03);
    let fog = Fog { color: Color::rgb(0.05, 0.06, 0.1), density: 0.5, begin: 20., end: 110., ..Default::default() };
    Ok(Stage {
        scene,
        environment: Environment {
            background: sky,
            ambient: Color::rgb(0.3, 0.4, 0.7),
            ambient_energy: 0.06,
            fog: Some(fog),
            lens: Some(Material::new(Grade { glow: 0.15, ..Default::default() })),
            ..Default::default()
        },
        cameras: vec![
            ("street", Vec3::new(-1.2, 3.4, 13.), Vec3::new(0.4, 1.2, -12.)),
            ("lantern", Vec3::new(-2.2, 1.7, 5.4), Vec3::new(-6., 0.6, 0.)),
        ],
        step: Box::new(step),
    })
}

/// A hall of 60 x 60 metres with 400 crates and a grid of lamps, every third of them a spotlight.
fn hall(lamps: u32, shadows: bool, moving: bool) -> Result<Stage> {
    let mut scene = Scene::new();
    let mut lights = vec![];
    scene.add(Node::from(plane(Vec2::new(60., 60.))?).material(paint(0.6, 0.6, 0.6, 0.9)));
    let block = cuboid(Vec3::new(0.8, 1.4, 0.8))?;
    for i in 0..400 {
        let place = at(noise(i) * 56. - 28., 0.7, noise(i + 1000) * 56. - 28.);
        scene.add(Node::from(block.clone()).material(paint(0.7, 0.5 + 0.3 * f64::from(noise(i)), 0.4, 0.7)).at(place));
    }
    let side = (f64::from(lamps).sqrt().ceil() as u32).max(1);
    let wide = 56. / side as f32;
    for i in 0..lamps {
        let color = Color::rgb(0.5 + 0.5 * f64::from(noise(i)), 0.7, 0.5 + 0.5 * f64::from(noise(i + 40)));
        let mut light = Light { color, energy: 2.5, range: f64::from(wide * 1.1).max(6.), ..Default::default() };
        let place =
            Vec3::new((i % side) as f32 * wide - 28. + wide / 2., 3.5, (i / side) as f32 * wide - 28. + wide / 2.);
        if i % 3 == 0 {
            light.spot = Some(Spot { shadow: false, angle: 50., attenuation: 0.8 });
        }
        let node = Node::from(light).at(aim(place, place - Vec3::UP));
        lights.push((scene.add(if shadows { node.casts(LampShadow::default()) } else { node }), place));
    }
    let step = move |scene: &mut Scene, t: f32| {
        for (i, &(id, home)) in lights.iter().enumerate().filter(|_| moving) {
            let (sin, cos) = (t + i as f32).sin_cos();
            scene[id].transform.origin = home + Vec3::new(sin * 0.6, 0., cos * 0.6);
        }
    };
    Ok(Stage {
        scene,
        environment: Environment { ambient_energy: 0.03, ..Default::default() },
        cameras: vec![("hall", Vec3::new(4., 14., 34.), Vec3::new(0., 0., 2.))],
        step: Box::new(step),
    })
}

fn pictures(gpu: &Gpu, folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder).map_err(|e| Fault::new(format!("Cannot make {}: {e}", folder.display())))?;
    let size = [1280, 720];
    for make in [room, street, || hall(256, true, true)] {
        let mut stage = make()?;
        for (name, from, to) in &stage.cameras {
            let mut renderer = Renderer::new(gpu, folder, Quality { size, ..Default::default() })?;
            let mut graph = Graph::new(gpu, 0)?;
            let environment = stage.environment.clone();
            let mut view = View { camera: aim(*from, *to).into(), environment, near: 0.05, ..Default::default() };
            renderer.load(gpu, &stage.scene, &view)?;
            renderer.finish_loading();
            for frame in 0..24 {
                view.time = frame as f32 / 30.;
                (stage.step)(&mut stage.scene, view.time);
                renderer.draw(gpu, &mut graph, &stage.scene, &view)?.0.wait(gpu)?;
                if frame % 8 == 7 {
                    let image = Image { width: size[0], height: size[1], rgba: renderer.read_back(gpu)? };
                    image.write_png(folder.join(format!("{name}-{}.png", frame / 8)))?;
                }
            }
            println!("{name}: {}", renderer.lamps()?);
        }
    }
    Ok(())
}

fn times(gpu: &Gpu) -> Result<()> {
    println!("{:28}  cpu ms        gpu ms        maps drawn", "median (best tenth)");
    let row = |lamps, shadows, moving| (lamps, shadows, moving);
    for (lamps, shadows, moving) in [
        row(8, true, false),
        row(8, true, true),
        row(32, true, false),
        row(32, true, true),
        row(128, true, false),
        row(128, true, true),
        row(256, false, false),
        row(256, false, true),
    ] {
        let mut stage = hall(lamps, shadows, moving)?;
        let mut renderer = Renderer::new(gpu, std::env::temp_dir(), Quality::default())?;
        renderer.set_lamp_quality(LampQuality { lamps: 256, ..Default::default() });
        let mut graph = Graph::new(gpu, 64)?;
        let (_, from, to) = stage.cameras[0];
        let environment = stage.environment.clone();
        let view = View { camera: aim(from, to).into(), environment, ..Default::default() };
        renderer.load(gpu, &stage.scene, &view)?;
        renderer.finish_loading();
        let (mut cpu, mut card, mut maps) = (vec![], vec![], 0);
        for frame in 0..300 {
            (stage.step)(&mut stage.scene, frame as f32 * 0.02);
            let begin = Instant::now();
            let submitted = renderer.draw(gpu, &mut graph, &stage.scene, &view)?.0;
            let spent = begin.elapsed().as_secs_f64() * 1e3;
            let timings = submitted.wait(gpu)?.ok_or_else(|| Fault::new("This card has no timestamps"))?;
            // The first pictures draw all maps.
            if frame >= 20 {
                cpu.push(spent);
                card.push(timings.span_ms);
                maps += renderer.lamps()?.redrawn;
            }
        }
        let count = cpu.len();
        for list in [&mut cpu, &mut card] {
            list.sort_by(f64::total_cmp);
        }
        println!(
            "{lamps:3} {:10} {:12}  {:.2} ({:.2})   {:.2} ({:.2})   {}",
            if shadows { "shadows" } else { "no shadow" },
            if moving { "moving" } else { "standing" },
            cpu[count / 2],
            cpu[count / 10],
            card[count / 2],
            card[count / 10],
            maps as usize / count
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let argument = std::env::args().nth(1).ok_or_else(|| Fault::new("Give a folder for the pictures, or --time"))?;
    let gpu = Gpu::headless()?;
    if argument == "--time" { times(&gpu) } else { pictures(&gpu, Path::new(&argument)) }
}
