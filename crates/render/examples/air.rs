//! Air that one can see: a church, a wood under a low sun, a street in the fog and a lamp in smoke.
//!
//! Write each of them with and without air: `cargo run --release -p agentengine-render --example air -- target/air`
//!
//! `-- --steps target/air` writes strips with more contrast. The camera moves by a few centimetres between them, to look for
//! steps and for what crawls.
//!
//! `-- --time` prints what the air costs at 1920x1080: milliseconds of the whole picture, and of the pass alone.
use agentengine_core::{Color, Fault, Result, Transform3D, Vec2, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::{
    library::{Glass, GradientSky, Standard, Unshaded, cuboid, plane, sphere},
    *,
};
use agentengine_testkit::Image;
use std::path::Path;

fn at(x: f32, y: f32, z: f32) -> Transform3D {
    Transform3D { origin: Vec3::new(x, y, z), ..Transform3D::IDENTITY }
}
fn aim(from: Vec3, to: Vec3) -> Transform3D {
    Transform3D { origin: from, ..Transform3D::IDENTITY }.looking_at(to, Vec3::UP)
}
fn paint(r: f64, g: f64, b: f64) -> Material {
    Material::new(Standard { albedo: Color::rgb(r, g, b), ..Default::default() })
}
/// Numbers without a pattern, the same on every run.
fn noise(i: u32) -> f32 {
    let mixed = (i ^ 0x5bd1_e995).wrapping_mul(2_654_435_761);
    ((mixed ^ mixed >> 15).wrapping_mul(1_597_334_677) >> 8) as f32 / 16_777_216.
}

struct Stage {
    name: &'static str,
    scene: Scene,
    environment: Environment,
    from: Vec3,
    to: Vec3,
}

/// A sun with shadows. `up` and `around` are degrees.
fn sunny(up: f32, around: f32, energy: f32, distance: f64, ambient: f32) -> Environment {
    let (up, around) = (up.to_radians(), around.to_radians());
    let sun = Vec3::new(up.cos() * around.sin(), up.sin(), -up.cos() * around.cos());
    let color = Color::rgb(1., 0.86, 0.68);
    Environment {
        ambient: Color::rgb(0.6, 0.72, 1.),
        ambient_energy: ambient,
        sky: Some(Material::new(GradientSky { sun, sun_color: color, ..Default::default() })),
        sun: Some(Directional {
            pose: Transform3D::IDENTITY.looking_at(-sun, Vec3::UP).into(),
            color,
            energy,
            ..Default::default()
        }),
        shadows: Some(Shadows { distance, split: 0.22, ..Default::default() }),
        range: Range::Scene { tone: Tone::Agx, exposure: 0. },
        ..Default::default()
    }
}

/// Twelve metres high, with narrow windows to the sun and two rows of pillars.
fn church(glass: bool) -> Result<Stage> {
    let mut scene = Scene::new();
    let (stone, floor, wood) = (paint(0.62, 0.58, 0.52), paint(0.4, 0.36, 0.32), paint(0.3, 0.19, 0.12));
    let mut put = |size: [f32; 3], m: &Material, x: f32, y: f32, z: f32| -> Result<()> {
        scene.add(Node::from(cuboid(Vec3::new(size[0], size[1], size[2]))?).material(m.clone()).at(at(x, y, z)));
        Ok(())
    };
    put([14., 0.4, 34.], &floor, 0., -0.2, -12.)?;
    put([14., 0.4, 34.], &stone, 0., 12.2, -12.)?;
    put([0.6, 12., 34.], &stone, -6.7, 6., -12.)?;
    put([14., 12., 0.6], &stone, 0., 6., -28.7)?;
    put([14., 12., 0.6], &stone, 0., 6., 4.7)?;
    put([0.6, 4., 34.], &stone, 6.7, 2., -12.)?;
    put([0.6, 1.6, 34.], &stone, 6.7, 11.2, -12.)?;
    for i in 0..9 {
        let z = 3.2 - i as f32 * 4.;
        // A window is 1.4 m wide, with a bar in its middle.
        put([0.6, 7., 2.6], &stone, 6.7, 7., z)?;
        put([0.12, 7., 0.12], &wood, 6.7, 7., z - 2.)?;
        if i % 2 == 1 {
            for x in [-3.4, 3.4] {
                put([0.9, 12., 0.9], &stone, x, 6., z)?;
            }
        }
    }
    for i in 0..7 {
        for x in [-1.9, 1.9] {
            put([2.4, 0.08, 0.5], &wood, x, 0.45, -5. - i as f32 * 1.6)?;
            put([2.4, 0.5, 0.06], &wood, x, 0.7, -4.75 - i as f32 * 1.6)?;
        }
    }
    if glass {
        let pane = Material::new(Glass { albedo: Color::new(0.5, 0.8, 0.75, 0.3), ..Default::default() });
        for (x, z) in [(-1.6, 0.5), (0.9, -8.)] {
            let place = Node::from(cuboid(Vec3::new(1.8, 3., 0.04))?).material(pane.clone()).at(at(x, 1.5, z));
            scene.add(place);
        }
    }
    let air = Air { density: 0.035, height: 0., scatter: 0.45, ..Default::default() };
    Ok(Stage {
        name: if glass { "glass" } else { "church" },
        scene,
        environment: Environment { air: Some(air), ..sunny(38., 112., 7., 60., 0.12) },
        from: Vec3::new(-2.2, 1.7, 3.6),
        to: Vec3::new(0.6, 4.2, -14.),
    })
}

/// Four hundred trees up to 90 metres away, with the sun behind them.
fn wood() -> Result<Stage> {
    let mut scene = Scene::new();
    let (bark, ground) = (paint(0.22, 0.16, 0.12), paint(0.2, 0.24, 0.12));
    let leaves = [paint(0.16, 0.3, 0.1), paint(0.22, 0.34, 0.1)];
    scene.add(Node::from(plane(Vec2::new(500., 500.))?).material(ground));
    let trunk = cuboid(Vec3::new(0.3, 9., 0.3))?;
    let mut crown = Surface::default();
    let leaf = cuboid(Vec3::new(0.55, 0.06, 0.4))?;
    for i in 0..260u32 {
        let [a, b, c] = [0, 1, 2].map(|k| noise(i * 3 + k) * 2. - 1.);
        let from = crown.positions.len() as u32;
        let part = &leaf.surfaces()[0];
        crown.positions.extend(part.positions.iter().map(|p| *p + Vec3::new(a * 2.2, b * 2.6, c * 2.2)));
        crown.normals.extend(part.normals.iter().copied());
        crown.uv.extend(part.uv.iter().copied());
        crown.indices.extend(part.indices.iter().map(|i| i + from));
    }
    let crown = Mesh::single(crown)?;
    for i in 0..400u32 {
        let (x, z) = (noise(i + 1000) * 110. - 55., 4. - noise(i + 3000) * 94.);
        if Vec2::new(x, z).length() < 3.5 || (x + z * 0.12).abs() < 1.6 {
            continue;
        }
        let high = 0.8 + 0.5 * noise(i + 5000);
        scene.add(Node::from(trunk.clone()).material(bark.clone()).at(at(x, 4.5 * high, z)));
        let crown = Node::from(crown.clone()).material(leaves[i as usize % 2].clone());
        scene.add(crown.at(at(x, 7.6 * high, z)));
    }
    let air = Air { density: 0.02, height: 14., scatter: 0.6, ..Default::default() };
    Ok(Stage {
        name: "wood",
        scene,
        environment: Environment { air: Some(air), ..sunny(17., 12., 5., 110., 0.3) },
        from: Vec3::new(0., 1.7, 6.),
        to: Vec3::new(0.6, 3.4, -20.),
    })
}

/// Lanterns on both sides, half of them with a shade and a shadow.
fn street(lanterns: u32) -> Result<Stage> {
    let mut scene = Scene::new();
    let (tar, stone, iron) = (paint(0.12, 0.12, 0.13), paint(0.4, 0.34, 0.3), paint(0.06, 0.06, 0.07));
    let glow = Material::new(Unshaded { albedo: Color::rgb(1., 0.85, 0.55) });
    scene.add(Node::from(plane(Vec2::new(60., 160.))?).material(tar).at(at(0., 0., -60.)));
    let (post, bulb) = (cuboid(Vec3::new(0.1, 4.4, 0.1))?, sphere(0.14, 12)?);
    let shade = cuboid(Vec3::new(0.7, 0.05, 0.7))?;
    for i in 0..9u32 {
        for side in [-1., 1.] {
            let house = cuboid(Vec3::new(8., 7. + 4. * noise(i + if side > 0. { 40 } else { 0 }), 10.4))?;
            scene.add(Node::from(house).material(stone.clone()).at(at(side * 11., 3.5, -(i as f32) * 11.)));
        }
    }
    for i in 0..lanterns {
        let side = if i % 2 == 0 { -1. } else { 1. };
        let (x, z) = (side * 4.6, -3. - i as f32 * 7.);
        scene.add(Node::from(post.clone()).material(iron.clone()).at(at(x, 2.2, z)));
        let light = Light { color: Color::rgb(1., 0.72, 0.42), energy: 6., range: 13., ..Default::default() };
        let head = scene.add(Node::from(bulb.clone()).material(glow.clone()).at(at(x, 4.2, z)));
        scene[head].shadow = Shadow::Off;
        if i % 4 < 2 {
            scene.child(head, Node::from(light))?;
        } else {
            scene.child(head, Node::from(shade.clone()).material(iron.clone()).at(at(0., 0.2, 0.)))?;
            let spot = Some(Spot { shadow: true, angle: 50., attenuation: 0.8 });
            let down = aim(Vec3::ZERO, Vec3::new(0., -1., 0.));
            scene.child(head, Node::from(Light { spot, energy: 12., ..light }).at(down))?;
        }
    }
    for i in 0..5u32 {
        let place = at(noise(i) * 5. - 2.5, 0.85, -5. - i as f32 * 4.3);
        scene.add(Node::from(cuboid(Vec3::new(0.45, 1.7, 0.3))?).material(paint(0.25, 0.2, 0.25)).at(place));
    }
    let night = GradientSky {
        top: Color::rgb(0.02, 0.03, 0.07),
        horizon: Color::rgb(0.06, 0.08, 0.13),
        ground: Color::rgb(0.02, 0.02, 0.03),
        sun_color: Color::BLACK,
        ..Default::default()
    };
    let environment = Environment {
        ambient: Color::rgb(0.4, 0.5, 0.8),
        ambient_energy: 0.04,
        sky: Some(Material::new(night)),
        range: Range::Scene { tone: Tone::Agx, exposure: 0. },
        air: Some(Air { density: 0.02, height: 12., scatter: 0.5, ..Default::default() }),
        ..Default::default()
    };
    let (from, to) = (Vec3::new(0.6, 1.7, 5.), Vec3::new(-0.4, 2.4, -20.));
    Ok(Stage { name: "street", scene, environment, from, to })
}

/// As many lamps as there are without a grid of them, which only a shadow brings.
fn plain() -> Result<Stage> {
    let mut scene = Scene::new();
    scene.add(Node::from(plane(Vec2::new(60., 160.))?).material(paint(0.12, 0.12, 0.13)).at(at(0., 0., -60.)));
    let light = Light { color: Color::rgb(1., 0.72, 0.42), energy: 6., range: 9., ..Default::default() };
    for i in 0..32 {
        let side = if i % 2 == 0 { -4.6 } else { 4.6 };
        scene.add(Node::from(light).at(at(side, 4.2, 4. - i as f32 * 3.5)));
    }
    Ok(Stage { name: "32 plain lamps", scene, ..street(0)? })
}

/// A lamp beside a fan, seen from the side, with smoke in its beam alone.
fn beam() -> Result<Stage> {
    let mut scene = Scene::new();
    scene.add(Node::from(plane(Vec2::new(60., 60.))?).material(paint(0.3, 0.3, 0.32)));
    scene.add(Node::from(cuboid(Vec3::new(60., 24., 0.4))?).material(paint(0.35, 0.3, 0.3)).at(at(0., 12., -9.)));
    for i in 0..4 {
        let blade = Node::from(cuboid(Vec3::new(0.05, 0.42, 5.))?).material(paint(0.1, 0.1, 0.1));
        scene.add(blade.at(at(-3.6, 1.2 + i as f32 * 0.8, 0.)));
    }
    let spot = Some(Spot { shadow: true, angle: 26., attenuation: 1.2 });
    let light = Light { color: Color::rgb(0.8, 0.9, 1.), energy: 40., range: 24., spot, ..Default::default() };
    scene.add(Node::from(light).at(aim(Vec3::new(-7., 2.6, 0.), Vec3::new(4., 1.8, 0.))));
    let clouds = [(-1., 2.4, 5.), (3.4, 2., 6.)]
        .map(|(x, y, size)| Cloud {
            place: at(x, y, 0.).into(),
            size: Vec3::new(size, 3.4, 4.),
            density: 0.5,
            edge: 0.9,
            ..Default::default()
        })
        .to_vec();
    let environment = Environment {
        ambient_energy: 0.03,
        range: Range::Scene { tone: Tone::Agx, exposure: 0. },
        air: Some(Air { density: 0.01, height: 0., clouds, ..Default::default() }),
        ..Default::default()
    };
    Ok(Stage { name: "beam", scene, environment, from: Vec3::new(0.5, 2., 10.), to: Vec3::new(0.5, 2.2, 0.) })
}

fn stages() -> Result<Vec<Stage>> {
    Ok(vec![church(false)?, church(true)?, wood()?, street(12)?, beam()?])
}
fn draw(gpu: &Gpu, size: [u32; 2], stage: &Stage, places: &[(Vec3, Option<Air>)]) -> Result<Vec<Image>> {
    let mut renderer = Renderer::new(gpu, "no folder", Quality { size, exact: true, ..Default::default() })?;
    let mut graph = Graph::new(gpu, 0)?;
    let mut all = vec![];
    for (aside, air) in places {
        let environment = Environment { air: air.clone(), ..stage.environment.clone() };
        let camera = aim(stage.from + *aside, stage.to + *aside).into();
        let view =
            View { camera, environment, projection: Projection::Perspective { fov_y: 60. }, ..Default::default() };
        renderer.draw(gpu, &mut graph, &stage.scene, &view)?.0.wait(gpu)?;
        all.push(Image { width: size[0], height: size[1], rgba: renderer.read_back(gpu)? });
    }
    Ok(all)
}
fn pictures(gpu: &Gpu, folder: &Path) -> Result<()> {
    for stage in stages()? {
        let air = stage.environment.air.clone();
        let all = draw(gpu, [1280, 720], &stage, &[(Vec3::ZERO, None), (Vec3::ZERO, air)])?;
        for (image, name) in all.iter().zip(["without", "with"]) {
            image.write_png(folder.join(format!("{}-{name}.png", stage.name)))?;
        }
    }
    Ok(())
}

/// The same part of pictures below each other, four times as far from grey as they are.
fn strip(images: &[Image], [x, y, w, h]: [usize; 4], gain: f32) -> Image {
    let mut rgba = vec![];
    for image in images {
        let part = |i: usize, j: usize| &image.rgba[(j * image.width as usize + i) * 4..][..3];
        let mean = (0..h).flat_map(|j| (0..w).map(move |i| (i, j))).map(|(i, j)| f32::from(part(x + i, y + j)[1]));
        let mean = mean.sum::<f32>() / (w * h) as f32;
        for j in 0..h {
            for i in 0..w {
                rgba.extend(part(x + i, y + j).iter().map(|v| (128. + (f32::from(*v) - mean) * gain) as u8));
                rgba.push(255);
            }
        }
    }
    Image { width: w as u32, height: (h * images.len()) as u32, rgba }
}
fn steps(gpu: &Gpu, folder: &Path) -> Result<()> {
    let size = [1920, 1080];
    for stage in stages()? {
        for (name, step) in [("aside", Vec3::RIGHT * 0.01), ("ahead", Vec3::FORWARD * 0.03)] {
            let places: Vec<_> = (0..8).map(|i| (step * f64::from(i), stage.environment.air.clone())).collect();
            let all = draw(gpu, size, &stage, &places)?;
            let image = strip(&all, [480, 380, 960, 110], 3.);
            image.write_png(folder.join(format!("{}-{name}-steps.png", stage.name)))?;
        }
    }
    Ok(())
}

fn times(gpu: &Gpu) -> Result<()> {
    let mut lamps = street(8)?;
    lamps.environment = Environment { air: lamps.environment.air.clone(), ..sunny(30., 150., 3., 60., 0.2) };
    lamps.name = "sun, 8 lamps";
    let mut empty = beam()?;
    empty.name = "no air in it";
    empty.environment.air = Some(Air { density: 0., ..Default::default() });
    for stage in [lamps, church(false)?, wood()?, street(12)?, beam()?, plain()?, empty] {
        let mut found = vec![];
        let air = stage.environment.air.clone().unwrap_or_default();
        let low = Air { quality: AirQuality::Low, ..air.clone() };
        let high = Air { quality: AirQuality::High, ..air.clone() };
        let looks = [None, Some(low), Some(air), Some(high)];
        let mut all = vec![];
        for air in looks {
            let renderer = Renderer::new(gpu, "no folder", Quality::default())?;
            let environment = Environment { air, ..stage.environment.clone() };
            let camera = aim(stage.from, stage.to).into();
            all.push((
                renderer,
                Graph::new(gpu, 64)?,
                View { camera, environment, ..Default::default() },
                vec![],
                vec![],
            ));
        }
        // In turns, because the card changes its clock.
        for frame in 0..240 {
            for (renderer, graph, view, whole, passes) in &mut all {
                let submitted = renderer.draw(gpu, graph, &stage.scene, view)?.0;
                let times = submitted.wait(gpu)?.ok_or_else(|| Fault::new("This card has no timestamps"))?;
                if frame >= 40 {
                    whole.push(times.span_ms);
                    passes.push(times.passes.iter().filter(|(name, _)| *name == "air").map(|(_, t)| t).sum::<f64>());
                }
            }
        }
        for (.., whole, passes) in &mut all {
            whole.sort_by(f64::total_cmp);
            passes.sort_by(f64::total_cmp);
            found.push([whole[whole.len() / 10], passes[passes.len() / 10]]);
        }
        let more = |i: usize| format!("{:.2} ({:.2})", found[i][0] - found[0][0], found[i][1]);
        println!(
            "{:14} {:.2} ms without. Low {}, medium {}, high {}",
            stage.name,
            found[0][0],
            more(1),
            more(2),
            more(3)
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut words = std::env::args().skip(1);
    let first = words.next().ok_or_else(|| Fault::new("Give a folder for the pictures, or --time"))?;
    let gpu = Gpu::headless()?;
    if first == "--time" {
        return times(&gpu);
    }
    let folder = if first == "--steps" { words.next().unwrap_or("target/air".into()) } else { first.clone() };
    std::fs::create_dir_all(&folder).map_err(|e| Fault::new(format!("Cannot make {folder}: {e}")))?;
    if first == "--steps" { steps(&gpu, folder.as_ref()) } else { pictures(&gpu, folder.as_ref()) }
}
