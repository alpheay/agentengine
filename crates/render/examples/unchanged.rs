//! Scenes that must look the same in every version of this crate, bit for bit.
//!
//! Write their pictures with the old code and with the new one, and compare the folders:
//! `cargo run --release -p agentengine-render --example unchanged -- target/before`
//!
//! With `--time` it prints the frame times at 1920x1080 instead. With `agx` or `neutral` at the end the scenes are
//! drawn as light and shown with this curve.
use agentengine_core::{Basis, Color, Fault, Result, Transform3D, Vec2, Vec3};
use agentengine_gpu::{Gpu, Graph, library as source};
use agentengine_render::{
    library::{Glass, Grade, GradientSky, Standard, Unshaded, cuboid, plane, sphere},
    *,
};
use agentengine_testkit::Image;
use std::{path::Path, time::Instant};

params! {
    /// The standard material, once with soft parts at half size and once blended at half size.
    struct Soft("soft") { albedo: Color = Color::WHITE, roughness: f32 = 0.6, unshaded: bool = false }
}
params! {
    struct Mist("mist") { albedo: Color = Color::new(0.6, 0.7, 1., 0.35), roughness: f32 = 0.6, unshaded: bool = false }
}

struct Stage {
    name: &'static str,
    scene: Scene,
    view: View,
    /// Turns and moves between the frames.
    movers: Vec<NodeId>,
}

fn at(x: f32, y: f32, z: f32) -> Transform3D {
    Transform3D { origin: Vec3::new(x, y, z), ..Transform3D::IDENTITY }
}
fn paint(albedo: Color, metallic: f32, roughness: f32) -> Material {
    Material::new(Standard { albedo, metallic, roughness, ..Default::default() })
}
fn look(from: Vec3, to: Vec3) -> Pose {
    Transform3D { origin: from, ..Transform3D::IDENTITY }.looking_at(to, Vec3::UP).into()
}
/// Numbers without a pattern, the same on every run.
fn noise(i: u32) -> f32 {
    (i.wrapping_mul(2_654_435_761).rotate_left(13).wrapping_mul(1_597_334_677) >> 8) as f32 / 16_777_216.
}
fn lamp(i: u32, range: f64) -> Light {
    let color = Color::rgb(0.5 + 0.5 * f64::from(noise(i * 3)), 0.8, 0.4 + 0.6 * f64::from(noise(i * 3 + 1)));
    Light { color, energy: 2., range, ..Default::default() }
}

fn bumps() -> Result<Texture> {
    let mut bytes = vec![];
    for i in 0..64 * 64 {
        let (x, y) = ((i % 64) as f32 / 64., (i / 64) as f32 / 64.);
        let slope = |v: f32| (127.5 + 60. * (v * std::f32::consts::TAU * 4.).sin()) as u8;
        bytes.extend([slope(x), slope(y), 220, 255]);
    }
    Texture::new(Pixels { size: [64, 64, 1], kind: TextureKind::D2, format: Format::Rgba8, bytes })
}

/// A yard with every kind of material, lit by all that a scene can have.
fn yard() -> Result<Stage> {
    let mut scene = Scene::new();
    let mut movers = vec![];
    let floor = scene.add(plane(Vec2::new(60., 60.))?);
    scene[floor].material_override = Some(Material::new(Standard {
        albedo: Color::rgb(0.5, 0.48, 0.45),
        roughness: 0.8,
        normal_enabled: true,
        normal_texture: bumps()?,
        ..Default::default()
    }));
    let (ball, block) = (sphere(0.5, 24)?, cuboid(Vec3::new(0.8, 1.6, 0.8))?);
    for i in 0..40u32 {
        let (x, z) = ((i % 8) as f32 * 2. - 7., (i / 8) as f32 * -2.4);
        let material = match i % 6 {
            0 => Material::new(Glass::default()),
            1 => Material::new(Unshaded { albedo: Color::rgb(0.2, 0.9, 0.6) }),
            2 => Material::new(Soft { albedo: Color::rgb(0.9, 0.4, 0.2), ..Default::default() }),
            _ => paint(Color::rgb(0.8, 0.5, 0.3), noise(i), 0.2 + 0.8 * noise(i + 90)),
        };
        let mesh = if i % 2 == 0 { &ball } else { &block };
        let id = scene.add(Node::from(mesh.clone()).material(material).at(at(x, 0.8, z)));
        if i % 5 == 0 {
            movers.push(id);
        }
    }
    scene.add(Node::from(cuboid(Vec3::new(3., 2., 0.1))?).material(Material::new(Mist::default())).at(at(0., 1., 1.5)));
    for i in 0..6 {
        let id = scene.add(Node::from(lamp(i, 6.)).at(at(i as f32 * 2.5 - 6., 1.8, -1. - 6. * noise(i))));
        movers.push(id);
    }
    let torch = Light {
        range: 18.,
        energy: 6.,
        spot: Some(Spot { shadow: true, angle: 32., attenuation: 1. }),
        ..Default::default()
    };
    movers.push(scene.add(Node::from(torch).at(at(1., 3.5, 6.).looking_at(Vec3::new(-1., 0., -4.), Vec3::UP))));
    let sun = look(Vec3::new(3., 5., 2.), Vec3::ZERO);
    let environment = Environment {
        ambient_energy: 0.35,
        sky: Some(Material::new(GradientSky { sun: Vec3::new(3., 5., 2.).normalized(), ..Default::default() })),
        reflection: true,
        lens: Some(Material::new(Grade { glow: 0.2, vignette: 0.2, ..Default::default() })),
        fog: Some(Fog { density: 0.6, begin: 8., end: 60., sun_scatter: 0.2, ..Default::default() }),
        sun: Some(Directional { pose: sun, energy: 0.9, ..Default::default() }),
        shadows: Some(Shadows { split: 0.3, distance: 40., ..Default::default() }),
        fill: Some(Directional { pose: look(Vec3::new(-4., 2., 3.), Vec3::ZERO), energy: 0.2, ..Default::default() }),
        ..Default::default()
    };
    let camera = look(Vec3::new(2., 3.2, 8.), Vec3::new(0., 0.8, -3.));
    Ok(Stage { name: "yard", scene, view: View { camera, environment, ..Default::default() }, movers })
}

/// A hall with more lamps than an object, and with `lamps` above 32 more than a picture can have.
fn hall(name: &'static str, lamps: u32) -> Result<Stage> {
    let mut scene = Scene::new();
    let mut movers = vec![];
    let wall = paint(Color::rgb(0.7, 0.7, 0.72), 0., 0.9);
    scene.add(Node::from(plane(Vec2::new(40., 80.))?).material(wall.clone()).at(at(0., 0., -30.)));
    scene.add(Node::from(cuboid(Vec3::new(0.4, 5., 80.))?).material(wall.clone()).at(at(-8., 2.5, -30.)));
    scene.add(Node::from(cuboid(Vec3::new(0.4, 5., 80.))?).material(wall).at(at(8., 2.5, -30.)));
    let crate_ = cuboid(Vec3::ONE)?;
    for i in 0..60 {
        let place = at(noise(i) * 14. - 7., 0.5, 2. - 60. * noise(i + 500));
        let id = scene.add(Node::from(crate_.clone()).material(paint(Color::rgb(0.6, 0.45, 0.3), 0.1, 0.6)).at(place));
        if i % 9 == 0 {
            movers.push(id);
        }
    }
    for i in 0..lamps {
        let mut light = lamp(i, 7.);
        if i % 3 == 0 {
            light.spot = Some(Spot { shadow: i == 0, angle: 38., attenuation: 0.8 });
        }
        let down = Transform3D { basis: Basis::from_axis_angle(Vec3::RIGHT, -1.3), ..Transform3D::IDENTITY };
        let place = Vec3::new(noise(i + 70) * 13. - 6.5, 3.6, 3. - f64::from(i) as f32 * 58. / lamps as f32);
        let id = scene.add(Node::from(light).at(Transform3D { origin: place, ..down }));
        if i % 7 == 0 {
            movers.push(id);
        }
    }
    let camera = look(Vec3::new(1., 2., 7.), Vec3::new(0., 1., -10.));
    let environment = Environment { ambient_energy: 0.08, ..Default::default() };
    Ok(Stage { name, scene, view: View { camera, environment, ..Default::default() }, movers })
}

/// Thousands of parts in an assembly and in a multimesh, from a parallel camera with one shadow map.
fn wreck() -> Result<Stage> {
    let mut scene = Scene::new();
    let metal = paint(Color::rgb(0.55, 0.6, 0.65), 0.7, 0.4);
    scene.add(Node::from(plane(Vec2::new(80., 80.))?).material(paint(Color::rgb(0.4, 0.42, 0.4), 0., 1.)));
    let mut mesh = cuboid(Vec3::new(0.5, 0.5, 0.5))?.surfaces()[0].clone();
    mesh.material = Some(metal.clone());
    let mesh = Mesh::single(mesh)?;
    let part = |i: u32| {
        let origin = Vec3::new((i % 24) as f32 * 0.52 - 6., 0.3 + (i / 24 % 9) as f32 * 0.52, (i / 216) as f32 * -0.52);
        Instance { transform: Transform3D { origin, ..Transform3D::IDENTITY }, ..Default::default() }
    };
    let parts = (0..4000).filter(|i| noise(*i) > 0.35).map(|i| Part { mesh: mesh.clone(), instance: part(i) });
    let hull = scene.add(Assembly::new(parts.collect())?);
    let grass = (0..3000).map(|i| Instance {
        transform: at(noise(i) * 30. - 15., 0.1, 14. - 30. * noise(i + 9000)),
        ..Default::default()
    });
    let blade = cuboid(Vec3::new(0.05, 0.4, 0.05))?;
    scene.add(Node::from(MultiMesh::new(blade, grass.collect())).material(paint(Color::rgb(0.3, 0.6, 0.25), 0., 1.)));
    let torch = Light {
        range: 30.,
        energy: 8.,
        spot: Some(Spot { shadow: true, angle: 25., attenuation: 1. }),
        ..Default::default()
    };
    let id = scene.add(Node::from(torch).at(at(-3., 5., 14.).looking_at(Vec3::new(0., 1., 0.), Vec3::UP)));
    let environment = Environment {
        ambient_energy: 0.2,
        sun: Some(Directional { pose: look(Vec3::new(-3., 4., 5.), Vec3::ZERO), energy: 0.5, ..Default::default() }),
        shadows: Some(Shadows { split: 1., distance: 60., normal_bias: 1., ..Default::default() }),
        ..Default::default()
    };
    let view = View {
        camera: look(Vec3::new(9., 9., 16.), Vec3::new(0., 1., 0.)),
        projection: Projection::Orthographic { height: 14. },
        environment,
        ..Default::default()
    };
    Ok(Stage { name: "wreck", scene, view, movers: vec![hull, id] })
}

/// Shaders of a game: they include the light of the engine.
fn shaders(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let glass = source("standard_glass.wgsl").ok_or_else(|| Fault::new("No glass"))?;
    let soft = glass
        .replacen("//! pass=transparent blend=mix cull=back depth=read", "//! pass=opaque early=half shadow=own", 1)
        .replacen(
            "#include \"include/lighting.wgsl\"",
            "#include \"include/lighting.wgsl\"\n#include \"include/early.wgsl\"",
            1,
        )
        .replacen(
            "    return lit();\n}",
            "    if EARLY { ALBEDO *= early_parts(in.clip, in.draw).first.rgb; }\n    return lit();\n}",
            1,
        )
        + "
@fragment
fn fs_half(in: Varyings, @builtin(front_facing) front: bool) -> Early {
    load_fragment(in.draw, in.clip, in.view_position, front);
    let stripes = 0.7 + 0.3 * sin(in.view_position * 9.0);
    return Early(vec4f(stripes, early_owner(in.draw)), vec4f(0.0));
}
";
    std::fs::write(folder.join("soft.wgsl"), soft)?;
    std::fs::write(folder.join("mist.wgsl"), glass.replacen("depth=read", "depth=read size=half reads=scene", 1))?;
    Ok(())
}

fn step(stage: &mut Stage, start: &[Transform3D], camera: Pose, frame: usize) {
    let t = frame as f32 * 0.21;
    for (i, (&id, home)) in stage.movers.iter().zip(start).enumerate() {
        let swing = (t + i as f32).sin() * 0.4;
        let turn = Basis::from_axis_angle(Vec3::UP, f64::from(swing));
        scene_move(
            &mut stage.scene,
            id,
            Transform3D { basis: turn * home.basis, origin: home.origin + Vec3::RIGHT * f64::from(swing) },
        );
    }
    stage.view.camera = camera;
    stage.view.camera.origin[0] += f64::from(t.sin());
    stage.view.camera.origin[2] -= f64::from(t) * 0.5;
    stage.view.time = t;
}
fn scene_move(scene: &mut Scene, id: NodeId, to: Transform3D) {
    scene[id].transform = to;
}

fn main() -> Result<()> {
    let argument = std::env::args().nth(1).ok_or_else(|| Fault::new("Give a folder for the pictures, or --time"))?;
    let time = argument == "--time";
    let range = match std::env::args().nth(2).as_deref() {
        None => Range::Display,
        Some("agx") => Range::Scene { tone: Tone::Agx, exposure: 0. },
        Some("neutral") => Range::Scene { tone: Tone::Neutral, exposure: 0. },
        Some(other) => return Err(Fault::new(format!("No tone {other}")).fix("Give agx or neutral, or nothing")),
    };
    let own = std::env::temp_dir().join(format!("agentengine-unchanged-{}", std::process::id()));
    shaders(&own)?;
    let gpu = Gpu::headless()?;
    if !time {
        std::fs::create_dir_all(&argument)?;
    }
    for make in [yard, || hall("few", 8), || hall("some", 24), || hall("many", 60), wreck] {
        for samples in if time { &[4][..] } else { &[1, 4] } {
            let mut stage = make()?;
            stage.view.environment.range = range;
            let size = if time { [1920, 1080] } else { [640, 360] };
            let quality = Quality { size, samples: *samples, ..Default::default() };
            let mut renderer = Renderer::new(&gpu, &own, quality)?;
            let mut graph = Graph::new(&gpu, if time { 64 } else { 0 })?;
            renderer.load(&gpu, &stage.scene, &stage.view)?;
            renderer.finish_loading();
            let start: Vec<_> = stage.movers.iter().map(|&id| stage.scene[id].transform).collect();
            let camera = stage.view.camera;
            let (mut cpu, mut card) = (vec![], vec![]);
            for frame in 0..if time { 400 } else { 6 } {
                step(&mut stage, &start, camera, if time { frame % 40 } else { frame });
                let begin = Instant::now();
                let submitted = renderer.draw(&gpu, &mut graph, &stage.scene, &stage.view)?.0;
                cpu.push(begin.elapsed().as_secs_f64() * 1e3);
                let timings = submitted.wait(&gpu)?;
                if time {
                    card.push(timings.ok_or_else(|| Fault::new("This card has no timestamps"))?.span_ms);
                } else {
                    let image = Image { width: size[0], height: size[1], rgba: renderer.read_back(&gpu)? };
                    image.write_png(Path::new(&argument).join(format!("{}-{samples}-{frame}.png", stage.name)))?;
                }
            }
            if time {
                for list in [&mut cpu, &mut card] {
                    list.sort_by(f64::total_cmp);
                }
                let at = |list: &[f64], part: usize| list[list.len() * part / 100];
                let (c, g) = (&cpu, &card);
                println!(
                    "{:6} cpu {:.3} ({:.3})  gpu {:.3} ({:.3}) ms, median and best tenth",
                    stage.name,
                    at(c, 50),
                    at(c, 10),
                    at(g, 50),
                    at(g, 10)
                );
            }
        }
    }
    std::fs::remove_dir_all(own)?;
    Ok(())
}
