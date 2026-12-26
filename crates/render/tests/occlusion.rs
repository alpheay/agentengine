//! Less light from everywhere in corners, and in nothing else.
use agentengine_core::{Color, Result, Transform3D, Vec2, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::{
    library::{Glass, Standard, cuboid, plane},
    *,
};

const SIZE: [u32; 2] = [480, 320];

fn at(x: f32, y: f32, z: f32) -> Transform3D {
    Transform3D { origin: Vec3::new(x, y, z), ..Transform3D::IDENTITY }
}
fn grey() -> Material {
    Material::new(Standard { albedo: Color::rgb(0.6, 0.6, 0.6), metallic_specular: 0., ..Default::default() })
}
/// A floor with a box in the middle, a metre wide.
fn floor_with_box(place: Transform3D) -> Result<Scene> {
    let mut scene = Scene::new();
    let root = scene.add(Node::default().at(place));
    scene.child(root, Node::from(plane(Vec2::new(40., 40.))?).material(grey()))?;
    scene.child(root, Node::from(cuboid(Vec3::ONE)?).material(grey()).at(at(0., 0.5, 0.)))?;
    Ok(scene)
}
/// From above the floor, with light from everywhere alone.
fn view(from: Vec3, to: Vec3) -> View {
    let place = Transform3D { origin: from, ..Transform3D::IDENTITY }.looking_at(to, Vec3::UP);
    let environment = Environment { ambient: Color::WHITE, ambient_energy: 0.8, ..Default::default() };
    View { camera: place.into(), environment, ..Default::default() }
}
fn wanted() -> Option<Occlusion> {
    Some(Occlusion { radius: 0.6, ..Default::default() })
}

struct Stage {
    gpu: Gpu,
    graph: Graph,
    renderer: Renderer,
}
impl Stage {
    fn new(samples: u32) -> Result<Self> {
        let gpu = Gpu::headless()?;
        let quality = Quality { size: SIZE, samples, shadow_size: 64, ..Default::default() };
        Ok(Self { graph: Graph::new(&gpu, 0)?, renderer: Renderer::new(&gpu, "no folder", quality)?, gpu })
    }
    /// Draw one picture. The numbers are how bright each pixel is.
    fn draw(&mut self, scene: &Scene, view: &View, occlusion: Option<Occlusion>) -> Result<Vec<u8>> {
        let environment = Environment { occlusion, ..view.environment.clone() };
        let view = View { environment, ..view.clone() };
        self.renderer.draw(&self.gpu, &mut self.graph, scene, &view)?.0.wait(&self.gpu)?;
        Ok(self.renderer.read_back(&self.gpu)?.chunks(4).map(|p| p[1]).collect())
    }
}
/// How much darker the second picture is at the pixel that shows a point.
fn darker(plain: &[u8], other: &[u8], view: &View, p: Vec3) -> i32 {
    let [x, y, z] = view.camera.inverse().apply([f64::from(p.x), f64::from(p.y), f64::from(p.z)]);
    let half = match view.projection {
        Projection::Perspective { fov_y } => (fov_y.to_radians() / 2.).tan() * -z,
        Projection::Orthographic { height } => height / 2.,
        Projection::Matrix(_) => unreachable!(),
    };
    let [w, h] = SIZE.map(f64::from);
    let pixel = ((h / 2. - y / half * h / 2.) as usize) * SIZE[0] as usize + (w / 2. + x / half * h / 2.) as usize;
    i32::from(plain[pixel]) - i32::from(other[pixel])
}

#[test]
fn a_corner_gets_darker_and_open_ground_does_not() -> Result<()> {
    use OcclusionQuality::*;
    let scene = floor_with_box(at(0., 0., 0.))?;
    let near = view(Vec3::new(0., 3., 4.), Vec3::ZERO);
    let flat = View { projection: Projection::Orthographic { height: 5. }, ..near.clone() };
    for (samples, quality) in [(1, Medium), (4, Medium), (4, Low), (4, High)] {
        let mut stage = Stage::new(samples)?;
        for view in [&near, &flat] {
            let wanted = wanted().map(|o| Occlusion { quality, ..o });
            let (plain, seen) = (stage.draw(&scene, view, None)?, stage.draw(&scene, view, wanted)?);
            let [corner, open, top] = [[0., 0., 0.56], [1.6, 0., 0.5], [0., 1., 0.]]
                .map(|[x, y, z]| darker(&plain, &seen, view, Vec3::new(x, y, z)));
            assert!(corner > 15 && open.abs() <= 2 && top.abs() <= 2, "{samples} {quality:?}: {corner} {open} {top}");
        }
    }
    Ok(())
}

#[test]
fn it_is_the_same_far_from_the_origin() -> Result<()> {
    let mut stage = Stage::new(4)?;
    let away = 1024. * 20_000.;
    let mut view = view(Vec3::new(0., 3., 4.), Vec3::ZERO);
    let here = stage.draw(&floor_with_box(at(0., 0., 0.))?, &view, wanted())?;
    view.camera.origin[0] += f64::from(away);
    let there = stage.draw(&floor_with_box(at(away, 0., 0.))?, &view, wanted())?;
    assert!(here == there);
    Ok(())
}

/// The sun and lamps know what is in their way, and nobody has measured what blends.
#[test]
fn other_light_and_other_things_stay_as_they_are() -> Result<()> {
    let mut stage = Stage::new(4)?;
    let mut lit = view(Vec3::new(0., 3., 4.), Vec3::ZERO);
    lit.environment.ambient_energy = 0.;
    let place = Transform3D { origin: Vec3::new(1., 3., 2.), ..Transform3D::IDENTITY }.looking_at(Vec3::ZERO, Vec3::UP);
    lit.environment.sun = Some(Directional { pose: place.into(), ..Default::default() });
    let mut scene = floor_with_box(at(0., 0., 0.))?;
    scene.add(Node::from(Light { energy: 2., range: 6., ..Default::default() }).at(at(-1., 2., 1.)));
    let plain = stage.draw(&scene, &lit, None)?;
    assert!(plain == stage.draw(&scene, &lit, wanted())?);

    // A pane in front of the dark corner, and the sky above.
    let mut even = view(Vec3::new(0., 1., 4.), Vec3::new(0., 0.8, 0.));
    even.environment.background = Color::rgb(0.2, 0.4, 0.8);
    let pane = Material::new(Glass { albedo: Color::new(0.5, 0.5, 0.5, 1.), roughness: 1., ..Default::default() });
    let id = scene.add(Node::from(cuboid(Vec3::new(1.6, 0.8, 0.02))?).material(pane).at(at(0., 0.2, 1.5)));
    let (plain, seen) = (stage.draw(&scene, &even, None)?, stage.draw(&scene, &even, wanted())?);
    for point in [[0., 0.1, 1.51], [0.5, 0.3, 1.51], [0., 2.2, 0.]] {
        let [x, y, z] = point;
        assert!(darker(&plain, &seen, &even, Vec3::new(x, y, z)).abs() <= 1, "{point:?}");
    }
    scene[id].visible = false;
    let (plain, seen) = (stage.draw(&scene, &even, None)?, stage.draw(&scene, &even, wanted())?);
    assert!(darker(&plain, &seen, &even, Vec3::new(0.1, 0.03, 0.51)) > 10);
    Ok(())
}

#[test]
fn a_thing_leaves_no_rim_on_a_wall_far_behind_it() -> Result<()> {
    let mut stage = Stage::new(1)?;
    let mut scene = Scene::new();
    scene.add(Node::from(cuboid(Vec3::new(40., 40., 1.))?).material(grey()).at(at(0., 0., -6.)));
    let wall = view(Vec3::new(0., 0., 4.), Vec3::ZERO);
    let alone = stage.draw(&scene, &wall, wanted())?;
    scene.add(Node::from(cuboid(Vec3::new(1., 2., 0.2))?).material(grey()));
    let (plain, seen) = (stage.draw(&scene, &wall, None)?, stage.draw(&scene, &wall, wanted())?);
    let rim = alone.iter().zip(&plain).zip(&seen).filter(|((alone, plain), _)| alone == plain);
    let most = rim.map(|((_, plain), seen)| plain.abs_diff(*seen)).max();
    assert!(most <= Some(3), "{most:?}");
    Ok(())
}

/// A narrow lens that looks down sees ground at every side, and nobody knows what is outside of the picture.
#[test]
fn open_ground_has_no_dark_rim_with_a_tone() -> Result<()> {
    let mut stage = Stage::new(1)?;
    let mut scene = Scene::new();
    scene.add(Node::from(plane(Vec2::new(200., 200.))?).material(grey()));
    let mut view = view(Vec3::new(0., 8., 18.), Vec3::new(0., 0.8, 0.));
    view.environment.range = Range::Scene { tone: Tone::Neutral, exposure: 0. };
    for projection in [Projection::Perspective { fov_y: 18. }, Projection::Orthographic { height: 6. }] {
        let view = View { projection, ..view.clone() };
        let (plain, seen) = (stage.draw(&scene, &view, None)?, stage.draw(&scene, &view, wanted())?);
        let most = plain.iter().zip(&seen).map(|(plain, seen)| plain.abs_diff(*seen)).max();
        assert!(most <= Some(2), "{projection:?}: {most:?}");
    }
    Ok(())
}

#[test]
fn nothing_is_made_without_it() -> Result<()> {
    let mut stage = Stage::new(1)?;
    let (scene, view) = (floor_with_box(at(0., 0., 0.))?, view(Vec3::new(0., 3., 4.), Vec3::ZERO));
    let first = stage.draw(&scene, &view, None)?;
    let made = stage.gpu.pipelines_made();
    // One that does nothing is none.
    let off = Some(Occlusion { strength: 0., ..Default::default() });
    assert!(first == stage.draw(&scene, &view, off)? && stage.gpu.pipelines_made() == made);
    assert!(!stage.renderer.costs().contains(&"occlusion".to_owned()));
    stage.draw(&scene, &view, wanted())?;
    assert!(stage.gpu.pipelines_made() > made && stage.renderer.costs().contains(&"occlusion".to_owned()));
    assert!(first == stage.draw(&scene, &view, None)?);

    let mut sealed = Stage::new(1)?;
    sealed.draw(&scene, &view, None)?;
    sealed.renderer.finish_loading();
    let fault = sealed.draw(&scene, &view, wanted()).unwrap_err();
    assert!(fault.cause == "Unloaded occlusion in play" && fault.fix.contains("preload_with"), "{fault}");
    // As the picture of a sky gives it.
    let mut sides = view.clone();
    sides.environment.ambient_along[1] = Vec3::ONE;
    let fault = sealed.draw(&scene, &sides, None).unwrap_err();
    assert!(fault.cause.contains("ambient_along"), "{fault}");
    Ok(())
}
