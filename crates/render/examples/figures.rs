//! Figures from their file to the picture, without a window.
//!
//! `cargo run -p agentengine-render --example figures -- sheets <folder>` draws contact sheets to look at, and
//! `cargo run --release -p agentengine-render --example figures -- measure` tells how long things take.
//! `... -- library CLIPS.glb BODY.glb ...` tells what eight characters with these clips cost, each with a copy of them
//! and all with one.
use agentengine_animation::{
    Animator, Feet, Library, MANNEQUIN, Poses, Rig, animate, attach_to_bone, mannequin, overlay, plant_feet,
};
use agentengine_assets::{Model, read_gltf};
use agentengine_core::{Color, Fault, Quat, Result, Transform3D, Vec2, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::library::{GradientSky, Standard, Unshaded, cuboid};
use agentengine_render::*;
use agentengine_testkit::Image;
use agentengine_world::{Entity, Transform, World};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

const STEP: f64 = 1. / 60.;
const GRAPH: &str = r#"
start = "ground"
[parameters]
speed = 0.0
[states.ground]
blend = "speed"
clips = { idle = 0, walk = 1.4, run = 3.9 }
pace = "speed"
[clips.walk]
root = "move"
[clips.run]
root = "move"
"#;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["sheets", folder] => sheets(Path::new(folder)),
        ["measure"] => measure(),
        ["library", clips, ref bodies @ ..] if !bodies.is_empty() => {
            shelf("a copy for each", clips, bodies, false)?;
            shelf("one for all", clips, bodies, true)
        }
        _ => Err(Fault::new("Say what to do").fix("`sheets <folder>`, `measure` or `library CLIPS.glb BODY.glb ..`")),
    }
}

/// A world with figures and what draws it.
struct Stage {
    gpu: Gpu,
    renderer: Renderer,
    scene: Scene,
    view: View,
    size: [u32; 2],
    world: World,
    library: Library,
    poses: Poses,
    skin: Skin,
    figures: BTreeMap<Entity, (NodeId, Figure)>,
}

impl Stage {
    fn new(size: [u32; 2]) -> Result<Self> {
        let gpu = Gpu::headless()?;
        let quality = Quality { size, samples: 4, shadow_size: 2048, ..Default::default() };
        let renderer = Renderer::new(&gpu, "no folder", quality)?;
        let model = mannequin();
        let materials = models::materials(model, |path| Err(Fault::new(format!("no image {path}"))))?;
        let mut library = Library::with_mannequin();
        library.add_graph("walker", "walker.toml", GRAPH).map_err(|mut faults| faults.remove(0))?;
        let mut view = View::default();
        let sun = Quat::from_axis_angle(Vec3::UP, 0.7) * Quat::from_axis_angle(Vec3::RIGHT, -0.9);
        view.environment = Environment {
            sky: Some(Material::new(GradientSky::default())),
            ambient: Color::new(0.75, 0.82, 0.95, 1.),
            ambient_energy: 0.4,
            sun: Some(Directional {
                pose: Transform3D { basis: sun.into(), origin: Vec3::ZERO }.into(),
                energy: 0.7,
                ..Default::default()
            }),
            shadows: Some(Shadows { split: 1., distance: 25., ..Default::default() }),
            ..Default::default()
        };
        Ok(Self {
            gpu,
            renderer,
            scene: Scene::new(),
            view,
            size,
            world: World::new(),
            library,
            poses: Poses::new(),
            skin: models::skin(model, &materials)?,
            figures: BTreeMap::new(),
        })
    }

    fn spawn(&mut self, name: &str, animator: Animator, place: Transform) -> Entity {
        let entity = self.world.spawn(name);
        self.world.with(entity, place).with(entity, animator);
        let figure = self.skin.figure();
        self.figures.insert(entity, (self.scene.add(figure.mesh()), figure));
        entity
    }

    fn step(&mut self) {
        animate(&mut self.world, &self.library, STEP);
        self.poses.update(&self.world, &self.library);
    }

    fn draw(&mut self) -> Result<Image> {
        for (entity, (node, figure)) in &self.figures {
            let shown = self.poses.figure(*entity, 1.).expect("it was updated");
            figure.pose(&shown.matrices, &shown.morphs)?;
            self.scene[*node].transform = self.world.global(*entity);
        }
        self.renderer.draw(&self.gpu, &mut Graph::new(&self.gpu, 0)?, &self.scene, &self.view)?.0.wait(&self.gpu)?;
        Ok(Image { width: self.size[0], height: self.size[1], rgba: self.renderer.read_back(&self.gpu)? })
    }

    /// Squares of half a metre, so that a foot that slides is seen.
    fn floor(&mut self, squares: i32, place: Transform3D) -> Result<()> {
        let mut surface = Surface::default();
        for (x, z) in (-squares..squares).flat_map(|x| (-squares..squares).map(move |z| (x, z))) {
            let first = surface.positions.len() as u32;
            let color = if (x + z) % 2 == 0 { Color::rgb(0.62, 0.62, 0.6) } else { Color::rgb(0.5, 0.52, 0.52) };
            for (dx, dz) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                surface.positions.push(Vec3::new((x + dx) as f32, 0., (z + dz) as f32) * 0.5);
                surface.normals.push(Vec3::UP);
                surface.colors.push(color);
            }
            surface.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
        }
        surface.material = Some(Material::new(Standard { vertex_color: true, ..Default::default() }));
        let id = self.scene.add(Mesh::single(surface)?);
        self.scene[id].transform = place;
        Ok(())
    }

    fn look(&mut self, from: Vec3, at: Vec3, fov: f64) {
        let place = Transform3D { basis: agentengine_core::Basis::IDENTITY, origin: from }.looking_at(at, Vec3::UP);
        self.view.camera = place.into();
        self.view.projection = Projection::Perspective { fov_y: fov };
    }

    fn at(&self, entity: Entity) -> Vec3 {
        self.world.global(entity).origin
    }
}

fn bar(size: Vec3, albedo: Color) -> Result<Node> {
    Ok(Node::from(cuboid(size)?).material(Material::new(Standard { albedo, ..Default::default() })))
}

fn facing(degrees: f64) -> Transform {
    Transform { rotation: Quat::from_axis_angle(Vec3::UP, degrees.to_radians()), ..Default::default() }
}

fn sheets(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder).map_err(|e| Fault::new(format!("{}: {e}", folder.display())))?;
    let save =
        |name: &str, images: &[Image], columns| Image::contact_sheet(images, columns)?.write_png(folder.join(name));
    save("walk.png", &cycle("walk", 1.4)?, 4)?;
    save("run.png", &cycle("run", 3.9)?, 4)?;
    save("blend.png", &blend()?, 4)?;
    save("slope.png", &slope()?, 4)?;
    save("close.png", &close()?, 4)?;
    save("others.png", &others()?, 6)?;
    save("crowd.png", &[crowd()?], 1)
}

/// Eight pictures of one cycle, seen from the side. The figure really walks, and the camera goes with it.
fn cycle(clip: &str, speed: f64) -> Result<Vec<Image>> {
    let mut stage = Stage::new([360, 480])?;
    stage.floor(40, Transform3D::IDENTITY)?;
    let mut animator = Animator::with_graph("mannequin", "walker");
    animator.set("speed", speed);
    let walker = stage.spawn("walker", animator, facing(-90.));
    let length = f64::from(stage.library.rig("mannequin").and_then(|rig| rig.clip(clip)).expect("a clip").length);
    let mut images = Vec::new();
    let (mut time, start) = (0., 1.);
    while images.len() < 8 {
        stage.step();
        time += STEP;
        if time >= start + length * images.len() as f64 / 8. {
            let at = stage.at(walker);
            stage.look(at + Vec3::new(0.6, 1.3, 3.4), at + Vec3::new(0., 0.88, 0.), 36.);
            images.push(stage.draw()?);
        }
    }
    Ok(images)
}

/// From standing to running in a third of a second.
fn blend() -> Result<Vec<Image>> {
    let mut stage = Stage::new([360, 480])?;
    stage.floor(40, Transform3D::IDENTITY)?;
    let walker = stage.spawn("walker", Animator::playing("mannequin", "idle"), facing(-120.));
    for _ in 0..30 {
        stage.step();
    }
    stage.world.get_mut::<Animator>(walker).expect("it has one").play("run", 0.33);
    let mut images = Vec::new();
    for step in 0..32 {
        if step % 4 == 0 {
            stage.look(Vec3::new(0.6, 1.3, 3.4), Vec3::new(0., 0.88, 0.), 36.);
            images.push(stage.draw()?);
        }
        stage.step();
    }
    Ok(images)
}

/// Without and with feet that find the ground: across a slope, up it, on stairs, and with the bones.
fn slope() -> Result<Vec<Image>> {
    let mut images = Vec::new();
    for planted in [false, true] {
        for (turn, stairs, bones) in [(0., false, false), (90., false, false), (-90., true, false), (0., false, true)] {
            let mut stage = Stage::new([360, 480])?;
            // It rises to the right.
            let tilt = Quat::from_axis_angle(Vec3::new(0., 0., 1.), 0.38);
            let mut ground: Box<dyn Fn(Vec3) -> (Vec3, Vec3)> = Box::new(move |p| {
                let normal = Transform3D { basis: tilt.into(), origin: Vec3::ZERO }.basis * Vec3::UP;
                (Vec3::new(p.x, -(p.x * normal.x + p.z * normal.z) / normal.y, p.z), normal)
            });
            if stairs {
                let height = |x: f32| ((x + 0.12) / 0.3).floor() * 0.17;
                for i in -5..6 {
                    let step = bar(Vec3::new(0.3, 1., 2.), Color::rgb(0.6, 0.58, 0.55))?;
                    let id = stage.scene.add(step);
                    let x = i as f32 * 0.3 + 0.03;
                    stage.scene[id].transform.origin = Vec3::new(x, height(x) - 0.5, 0.);
                }
                ground = Box::new(move |p| (Vec3::new(p.x, height(p.x), p.z), Vec3::UP));
            } else {
                stage.floor(6, Transform3D { basis: tilt.into(), origin: Vec3::ZERO })?;
            }
            let figure = stage.spawn("figure", Animator::playing("mannequin", "idle"), facing(turn));
            if planted {
                stage.world.with(figure, Feet::default());
            }
            for _ in 0..60 {
                animate(&mut stage.world, &stage.library, STEP);
                plant_feet(&mut stage.world, &stage.library, STEP, |_, from, _| Some(ground(from)));
            }
            stage.poses.update(&stage.world, &stage.library);
            if bones {
                draw_bones(&mut stage, figure)?;
            }
            stage.look(Vec3::new(0.4, 1.1, -3.4), Vec3::new(0., 0.8, 0.), 36.);
            images.push(stage.draw()?);
        }
    }
    Ok(images)
}

fn draw_bones(stage: &mut Stage, figure: Entity) -> Result<()> {
    let bones = overlay(&stage.world, &stage.library, figure, false).expect("a figure");
    for (from, to, color) in bones.lines {
        let line = cuboid(Vec3::new(0.012, 0.012, (to - from).length() as f32))?;
        let id = stage.scene.add(Node::from(line).material(Material::new(Unshaded { albedo: color })));
        // In front of the body, towards the camera.
        let middle = (from + to) * 0.5 + Vec3::new(0., 0., -0.3);
        stage.scene[id].transform = Transform3D { basis: agentengine_core::Basis::IDENTITY, origin: middle }
            .looking_at(middle + (to - from), Vec3::new(0.1, 0.2, 1.));
    }
    Ok(())
}

/// The bends of the body from near.
fn close() -> Result<Vec<Image>> {
    let mut stage = Stage::new([480, 480])?;
    stage.floor(8, Transform3D::IDENTITY)?;
    let figure = stage.spawn("figure", Animator::playing("mannequin", "idle"), facing(0.));
    let mut images = Vec::new();
    let body = Vec3::new(0., 1.2, 0.);
    for (clip, seconds, from, at) in [
        ("idle", 0.5, Vec3::new(-0.5, 1.6, -1.5), body),
        ("idle", 0.5, Vec3::new(0.6, 1.5, 1.5), body),
        ("run", 0.12, Vec3::new(1.5, 1.4, -0.6), body),
        ("run", 0.12, Vec3::new(1.6, 0.6, -0.3), Vec3::new(0., 0.5, 0.)),
        ("jump", 0.15, Vec3::new(1.6, 0.8, -0.8), Vec3::new(0., 0.6, 0.)),
        ("wave", 0.8, Vec3::new(0.3, 1.6, -1.5), Vec3::new(0.2, 1.4, 0.)),
        ("walk", 0.3, Vec3::new(0.9, 0.4, -0.9), Vec3::new(0., 0.15, 0.)),
        ("idle", 0.5, Vec3::new(0.15, 1.75, -0.75), Vec3::new(0., 1.62, 0.)),
    ] {
        *stage.world.get_mut::<Animator>(figure).expect("it has one") = Animator::playing("mannequin", clip);
        for _ in 0..(seconds / STEP) as usize {
            stage.step();
        }
        stage.look(from, at, 40.);
        images.push(stage.draw()?);
    }
    Ok(images)
}

/// Jump, fall, wave with something in the hand, and looking and reaching at once.
fn others() -> Result<Vec<Image>> {
    let mut images = Vec::new();
    for (clip, seconds) in [("jump", 0.8), ("fall", 0.6), ("wave", 1.6)] {
        let mut stage = Stage::new([320, 420])?;
        stage.floor(8, Transform3D::IDENTITY)?;
        let figure = stage.spawn("figure", Animator::playing("mannequin", clip), facing(-150.));
        let torch = stage.world.spawn("torch");
        stage.world.with(torch, Transform::default());
        attach_to_bone(&mut stage.world, torch, figure, "hand.r")?;
        let stick = stage.scene.add(bar(Vec3::new(0.03, 0.03, 0.5), Color::rgb(0.8, 0.4, 0.1))?);
        if clip == "wave" {
            let animator = stage.world.get_mut::<Animator>(figure).expect("it has one");
            animator.look_at("head", Vec3::new(2., 1., 2.));
            animator.reach("hand.l", Vec3::new(-0.1, 1., 0.45));
        }
        stage.look(Vec3::new(0.8, 1.4, 3.6), Vec3::new(0., 0.95, 0.), 38.);
        let steps = (seconds / STEP) as usize;
        for step in 1..=steps {
            stage.step();
            if step % (steps / 6) == 0 && step / (steps / 6) <= 6 {
                stage.scene[stick].transform = stage.world.global(torch);
                images.push(stage.draw()?);
            }
        }
    }
    Ok(images)
}

/// Two hundred that walk and run in all directions.
fn crowd() -> Result<Image> {
    let mut stage = Stage::new([1600, 900])?;
    stage.view.environment.shadows = Some(Shadows { split: 0.3, distance: 60., ..Default::default() });
    stage.floor(60, Transform3D::IDENTITY)?;
    for i in 0..200 {
        let mut animator = Animator::with_graph("mannequin", "walker");
        animator.set("speed", f64::from(i % 7) * 0.65);
        let mut place = facing(f64::from(i * 47 % 360));
        place.position = Vec3::new((i % 20) as f32 * 1.3 - 12.4, 0., -(i / 20) as f32 * 1.6);
        stage.spawn(&format!("walker {i}"), animator, place);
    }
    for _ in 0..40 {
        stage.step();
    }
    stage.look(Vec3::new(0., 4.5, 9.), Vec3::new(0., 0.6, -4.), 45.);
    stage.draw()
}

/// The middle of some runs, in milliseconds.
fn median(times: usize, mut work: impl FnMut() -> Result<f64>) -> Result<f64> {
    let mut all = (0..times).map(|_| work()).collect::<Result<Vec<_>>>()?;
    all.sort_by(f64::total_cmp);
    Ok(all[times / 2])
}

fn timed(work: impl FnOnce()) -> f64 {
    let start = Instant::now();
    work();
    start.elapsed().as_secs_f64() * 1000.
}

fn measure() -> Result<()> {
    let read = || read_gltf("mannequin.glb", MANNEQUIN, |_| None);
    println!("read the .glb: {:.2} ms", median(20, || Ok(timed(|| drop(read()))))?);
    let model: &Model = mannequin();
    println!("rig and clips from the model: {:.2} ms", median(20, || Ok(timed(|| drop(Rig::of(model)))))?);
    let materials = models::materials(model, |_| Err(Fault::new("no image")))?;
    println!("skin from the model: {:.2} ms", median(20, || Ok(timed(|| drop(models::skin(model, &materials)))))?);

    let mut library = Library::with_mannequin();
    library.add_graph("walker", "walker.toml", GRAPH).map_err(|mut faults| faults.remove(0))?;
    let mut world = World::new();
    for i in 0..1000 {
        let mut animator = Animator::with_graph("mannequin", "walker");
        // Between two clips, so that each pose is a blend.
        animator.set("speed", 0.3 + f64::from(i % 10) * 0.3);
        let entity = world.spawn(&format!("walker {i}"));
        world.with(entity, Transform::default()).with(entity, animator);
    }
    let mut poses = Poses::new();
    animate(&mut world, &library, STEP);
    poses.update(&world, &library);
    println!(
        "1,000 animators, `animate`: {:.2} ms",
        median(200, || Ok(timed(|| animate(&mut world, &library, STEP))))?
    );
    let update = median(200, || Ok(timed(|| poses.update(&world, &library))))?;
    println!("1,000 blended poses, `Poses::update` on all threads: {update:.2} ms");
    println!(
        "1,000 figures between two steps, `Poses::figures`: {:.2} ms",
        median(200, || Ok(timed(|| drop(poses.figures(0.5)))))?
    );
    bend(500, 10_000)
}

/// Load the files of eight characters and let each of them play.
fn shelf(what: &str, clips: &str, bodies: &[&str], shared: bool) -> Result<()> {
    let read = |file: &str| read_gltf(file, &std::fs::read(file)?, |_| None).map(|read| read.model);
    let build = || -> Result<Library> {
        let mut library = Library::new();
        for i in 0..8 {
            let name = format!("body {i}");
            library.add(&name, &read(bodies[i % bodies.len()])?);
            if !shared {
                library.add_clips(&name, clips, &read(clips)?)?;
            }
        }
        let mut graph = String::new();
        if shared {
            library.share_clips("clips", &read(clips)?);
            graph.push_str("clips_from = \"clips\"");
        }
        library.add_graph("all", "all.toml", &graph).map_err(|mut faults| faults.remove(0))?;
        let mut world = World::new();
        for i in 0..8 {
            let entity = world.spawn("");
            world
                .with(entity, Transform::default())
                .with(entity, Animator::with_graph(format!("body {i}"), if shared { "all" } else { "" }));
        }
        animate(&mut world, &library, STEP);
        Ok(library)
    };
    let library = build()?;
    let time = median(9, || Ok(timed(|| drop(build()))))?;
    let keys = library.clip_memory() as f64 / 1e6;
    println!("{what}: 8 characters are ready after {time:.1} ms, their clips take {keys:.2} MB");
    Ok(())
}

/// Figures of a tube with many vertices, each bent anew for every picture.
fn bend(count: usize, vertices: usize) -> Result<()> {
    let joints = 24;
    let (around, along) = (50, vertices / 50);
    let mut surface = Surface { material: Some(Material::new(Standard::default())), ..Default::default() };
    let mut bends = Bends::default();
    for (y, x) in (0..along).flat_map(|y| (0..around).map(move |x| (y, x))) {
        let turn = Quat::from_axis_angle(Vec3::UP, std::f64::consts::TAU * x as f64 / around as f64);
        let out = Transform3D { basis: turn.into(), origin: Vec3::ZERO }.basis * Vec3::RIGHT;
        let height = y as f32 / (along - 1) as f32;
        surface.positions.push(out * 0.2 + Vec3::new(0., height * 1.8, 0.));
        surface.normals.push(out);
        surface.uv.push(Vec2::new(x as f32 / around as f32, height));
        let joint = height * (joints - 1) as f32;
        let (below, above) = (joint.floor() as u16, (joint.floor() as u16 + 1).min(joints as u16 - 1));
        bends.joints.push([below, above, 0, 0]);
        bends.weights.push([1. - joint.fract(), joint.fract(), 0., 0.]);
        if y + 1 < along {
            let (a, b) = ((y * around + x) as u32, (y * around + (x + 1) % around) as u32);
            surface.indices.extend([a, a + around as u32, b, b, a + around as u32, b + around as u32]);
        }
    }
    let skin = Skin::new(Mesh::single(surface)?, vec![bends], joints)?;
    let gpu = Gpu::headless()?;
    let quality = Quality { size: [1280, 720], samples: 1, shadow_size: 1024, ..Default::default() };
    let mut renderer = Renderer::new(&gpu, "no folder", quality)?;
    let mut scene = Scene::new();
    let side = (count as f64).sqrt().ceil() as usize;
    let figures: Vec<Figure> = (0..count).map(|_| skin.figure()).collect();
    for (i, figure) in figures.iter().enumerate() {
        let id = scene.add(figure.mesh());
        scene[id].transform.origin = Vec3::new((i % side) as f32 - side as f32 / 2., 0., -((i / side) as f32) - 3.);
    }
    let mut view = View::default();
    view.camera.origin = [0., 6., 6.];
    let start = Instant::now();
    renderer.load(&gpu, &scene, &view)?;
    println!("{count} figures of {vertices} vertices, load once: {:.0} ms", start.elapsed().as_secs_f64() * 1000.);
    let mut graph = Graph::new(&gpu, 32)?;
    let mut lists: [Vec<f64>; 4] = Default::default();
    for picture in 0..60 {
        let swing = |joint: usize| Transform3D {
            basis: Quat::from_axis_angle(Vec3::RIGHT, 0.01 * (picture % 20) as f64 * joint as f64 / 8.).into(),
            origin: Vec3::ZERO,
        };
        let pose: Vec<Transform3D> = (0..joints).map(swing).collect();
        let start = Instant::now();
        for figure in &figures {
            figure.pose(&pose, &[])?;
        }
        let posed = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        let frame = renderer.draw(&gpu, &mut graph, &scene, &view)?.0;
        let drawn = start.elapsed().as_secs_f64() * 1000.;
        let Some(timings) = frame.wait(&gpu)? else { return Err(Fault::new("The card has no clock")) };
        let own = timings.passes.iter().find(|(name, _)| *name == "figures");
        let bend = own.ok_or_else(|| Fault::new("No figure was bent"))?.1;
        // The first pictures warm everything up.
        if picture >= 10 {
            for (list, value) in lists.iter_mut().zip([posed, drawn, bend, timings.span_ms]) {
                list.push(value);
            }
        }
    }
    let [posed, drawn, bend, span] = lists.map(|mut list| {
        list.sort_by(f64::total_cmp);
        list[list.len() / 2]
    });
    println!("  `Figure::pose` for all: {posed:.2} ms, `draw` on the processor: {drawn:.2} ms");
    println!("  on the card: bending {bend:.2} ms of {span:.2} ms");
    Ok(())
}
