//! Air that one can see is bright where light comes through it, and dark in the shadow of something.
use agentengine_core::{Color, Result, Transform3D, Vec2, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::{
    library::{Glass, Standard, Unshaded, cuboid, plane},
    *,
};

const SIZE: [u32; 2] = [240, 160];
const AGX: Range = Range::Scene { tone: Tone::Agx, exposure: 0. };

fn at(x: f32, y: f32, z: f32) -> Transform3D {
    Transform3D { origin: Vec3::new(x, y, z), ..Transform3D::IDENTITY }
}
fn aim(from: Vec3, to: Vec3) -> Transform3D {
    Transform3D { origin: from, ..Transform3D::IDENTITY }.looking_at(to, Vec3::UP)
}
/// It throws no light back, so all that is to be seen before it is air.
fn black() -> Material {
    Material::new(Unshaded { albedo: Color::BLACK })
}
fn block(size: Vec3, place: Transform3D) -> Result<Node> {
    Ok(Node::from(cuboid(size)?).material(black()).at(place))
}
fn air() -> Air {
    Air { density: 0.05, height: 0., scatter: 0., ..Default::default() }
}
/// From 10 metres before the origin, in the dark.
fn view(air: Option<Air>) -> View {
    let environment = Environment { ambient_energy: 0., air, ..Default::default() };
    View { camera: at(0., 0., 10.).into(), environment, ..Default::default() }
}
fn sun_from(way: Vec3) -> Option<Directional> {
    let pose = Transform3D::IDENTITY.looking_at(-way, Vec3::UP);
    Some(Directional { pose: pose.into(), energy: 4., ..Default::default() })
}
/// A wall on the right that lets the sun through between 0 and 2 metres of height, and a black one behind all.
fn slit() -> Result<(Scene, View)> {
    slit_at(at(0., 0., 0.))
}
fn slit_at(place: Transform3D) -> Result<(Scene, View)> {
    let mut scene = Scene::new();
    let root = scene.add(Node::default().at(place));
    for y in [-10., 12.] {
        scene.child(root, block(Vec3::new(1., 20., 60.), at(8., y, 0.))?)?;
    }
    scene.child(root, block(Vec3::new(60., 60., 1.), at(0., 0., -8.))?)?;
    let mut view = view(Some(air()));
    view.environment.sun = sun_from(Vec3::RIGHT);
    view.environment.shadows = Some(Shadows { distance: 60., ..Default::default() });
    Ok((scene, view))
}

struct Stage {
    gpu: Gpu,
    graph: Graph,
    renderer: Renderer,
}
impl Stage {
    fn new(samples: u32) -> Result<Self> {
        Self::large(SIZE, samples)
    }
    fn large(size: [u32; 2], samples: u32) -> Result<Self> {
        let gpu = Gpu::headless()?;
        let quality = Quality { size, samples, shadow_size: 1024, ..Default::default() };
        Ok(Self { graph: Graph::new(&gpu, 0)?, renderer: Renderer::new(&gpu, "no folder", quality)?, gpu })
    }
    /// Draw one picture. The numbers are how bright each pixel is.
    fn draw(&mut self, scene: &Scene, view: &View) -> Result<Vec<u8>> {
        self.renderer.draw(&self.gpu, &mut self.graph, scene, view)?.0.wait(&self.gpu)?;
        let rgba = self.renderer.read_back(&self.gpu)?;
        Ok(rgba.chunks(4).map(|p| p[1]).collect())
    }
    fn shows_air(&self) -> bool {
        self.renderer.costs().contains(&"air".to_owned())
    }
}
/// How bright a picture is around the pixel that shows a point.
fn seen(picture: &[u8], view: &View, x: f32, y: f32, z: f32) -> i32 {
    let [x, y, z] = view.camera.inverse().apply([x, y, z].map(f64::from));
    let half = match view.projection {
        Projection::Perspective { fov_y } => (fov_y.to_radians() / 2.).tan() * -z,
        Projection::Orthographic { height } => height / 2.,
        Projection::Matrix(_) => unreachable!(),
    };
    let [w, h] = SIZE.map(f64::from);
    let [x, y] = [w / 2. + x / half * h / 2., h / 2. - y / half * h / 2.].map(|v| v as usize);
    let block = (0..9).map(|i| i32::from(picture[(y + i / 3 - 1) * SIZE[0] as usize + x + i % 3 - 1]));
    block.sum::<i32>() / 9
}

#[test]
fn the_sun_makes_a_beam_through_a_window() -> Result<()> {
    use AirQuality::*;
    let (scene, wide) = slit()?;
    let flat = View { projection: Projection::Orthographic { height: 12. }, ..wide.clone() };
    for (samples, range, quality) in [(1, AGX, Medium), (4, AGX, Low), (4, AGX, High), (4, Range::Display, Medium)] {
        let mut stage = Stage::new(samples)?;
        for view in [&wide, &flat] {
            let mut view = view.clone();
            view.environment.range = range;
            view.environment.air = Some(Air { quality, ..air() });
            let picture = stage.draw(&scene, &view)?;
            let [beam, above, below] = [1., 4., -2.5].map(|y| seen(&picture, &view, 0., y, 0.));
            // From the eye upwards one looks through the beam first. A flat view looks beside it.
            let is_flat = matches!(view.projection, Projection::Orthographic { .. });
            let above_is_right = if is_flat { above < 12 } else { above < beam - 20 };
            assert!(beam > 60 && below < 12 && above_is_right, "{range:?} {quality:?}: {beam} {above} {below}");
        }
    }
    Ok(())
}

/// With its own map, with one in the atlas, and without any.
#[test]
fn a_lamp_glows_but_not_in_the_shadow_of_a_board() -> Result<()> {
    let mut stage = Stage::new(1)?;
    let light = Light { energy: 5., range: 9., ..Default::default() };
    let spot = Some(Spot { shadow: true, angle: 60., attenuation: 1. });
    let down = aim(Vec3::new(0., 2., 0.), Vec3::ZERO);
    let other = aim(Vec3::new(30., 0., 0.), Vec3::new(30., 0., -1.));
    let mut view = view(Some(air()));
    view.environment.range = AGX;
    let mut brightness = vec![];
    for (casts, lamps) in [
        (true, vec![Node::from(Light { spot, ..light }).at(down)]),
        (true, vec![Node::from(Light { spot, ..light }).at(down), Node::from(Light { spot, ..light }).at(other)]),
        (true, vec![Node { casts: Some(LampShadow::default()), ..Node::from(light).at(at(0., 2., 0.)) }]),
        (false, vec![Node::from(light).at(at(0., 2., 0.))]),
    ] {
        let mut scene = Scene::new();
        lamps.into_iter().for_each(|lamp| _ = scene.add(lamp));
        let board = scene.add(block(Vec3::new(1.2, 0.1, 2.), at(0., 1., 0.))?);
        let shaded = stage.draw(&scene, &view)?;
        scene[board].visible = false;
        let open = stage.draw(&scene, &view)?;
        let [lit, dark] = [&open, &shaded].map(|picture| seen(picture, &view, 0., -0.6, 0.));
        assert!(lit > 25 && if casts { dark < lit * 7 / 10 } else { dark == lit }, "{casts}: {lit} {dark}");
        brightness.push(lit);
    }
    // Stronger lamps in the air leave the surfaces as they are.
    let mut scene = Scene::new();
    scene.add(Node::from(light).at(at(0., 2., 0.)));
    view.environment.air = Some(Air { lamps: 3., ..air() });
    assert!(seen(&stage.draw(&scene, &view)?, &view, 0., -0.6, 0.) > brightness[3] + 20);
    Ok(())
}

/// The grid ends at 160 metres, and the sky has no distance at all.
#[test]
fn what_is_far_away_and_the_sky_meet() -> Result<()> {
    let mut stage = Stage::new(1)?;
    for (range, height) in [(AGX, 0.), (AGX, 40.), (Range::Display, 0.)] {
        let mut scene = Scene::new();
        scene.add(Node::from(plane(Vec2::new(9000., 9000.))?).material(black()).at(at(0., -3., 0.)));
        let mut view = view(Some(Air { density: 0.006, height, ..air() }));
        (view.environment.range, view.environment.sun, view.far) = (range, sun_from(Vec3::UP), 9000.);
        view.environment.background = Color::rgb(0.9, 0., 0.9);
        (view.environment.ambient, view.environment.ambient_energy) = (Color::rgb(0.3, 0.4, 0.6), 0.5);
        let picture = stage.draw(&scene, &view)?;
        let column = picture.iter().skip(SIZE[0] as usize / 2).step_by(SIZE[0] as usize);
        let rows: Vec<_> = column.map(|v| i32::from(*v)).collect();
        // From the horizon to the feet it gets darker, more and more slowly. A seam would be a larger step in between.
        let ground = &rows[82..];
        let steps: Vec<_> = ground.windows(2).map(|pair| pair[0] - pair[1]).collect();
        assert!(
            steps.windows(2).all(|pair| pair[1] <= pair[0].max(0) + 3) && ground[0] > ground[70] + 40,
            "{ground:?}"
        );
        assert!((rows[79] - rows[80]).abs() <= 3, "{height}: {:?}", &rows[70..90]);
        if height == 0. {
            assert!((rows[0] - rows[78]).abs() <= 2, "without a height there is no sky: {rows:?}");
        }
    }
    Ok(())
}

/// Land that ends behind the end of the old fog has no edge before the sky, as without air.
#[test]
fn land_in_the_old_fog_and_the_sky_meet() -> Result<()> {
    let mut stage = Stage::new(1)?;
    let mut scene = Scene::new();
    scene.add(Node::from(plane(Vec2::new(150., 150.))?).material(black()).at(at(0., -3., 0.)));
    let green = Color::rgb(0.1, 0.6, 0.2);
    for (range, haze) in [(AGX, 1.), (Range::Display, 1.), (AGX, 0.95)] {
        let mut view = view(Some(Air { density: 0.02, height: 20., ..air() }));
        (view.environment.range, view.environment.background) = (range, green);
        (view.environment.ambient, view.environment.ambient_energy) = (Color::rgb(0.9, 0.2, 0.9), 0.5);
        view.environment.fog = Some(Fog { color: green, begin: 0., end: 60., density: haze, ..Fog::default() });
        let picture = stage.draw(&scene, &view)?;
        let column = picture.iter().skip(SIZE[0] as usize / 2).step_by(SIZE[0] as usize);
        let rows: Vec<_> = column.map(|v| i32::from(*v)).skip(76).take(12).collect();
        assert!(rows.windows(2).all(|pair| (pair[0] - pair[1]).abs() <= 3), "{range:?} {haze}: {rows:?}");
    }
    Ok(())
}

/// Each surface has the air up to its own place. So a pane that cannot be seen changes nothing, also far inside of it.
#[test]
fn glass_stands_in_the_air() -> Result<()> {
    let (mut scene, mut view) = slit()?;
    let mut stage = Stage::new(1)?;
    for range in [AGX, Range::Display] {
        view.environment.range = range;
        let plain = stage.draw(&scene, &view)?;
        let clear = Glass { albedo: Color::new(1., 1., 1., 0.), unshaded: true, ..Default::default() };
        let pane = scene.add(Node::from(plane(Vec2::new(9., 9.))?).material(Material::new(clear)));
        scene[pane].transform = at(0., 0., 0.).rotated(Vec3::RIGHT, 1.5707964);
        let glass = stage.draw(&scene, &view)?;
        let most = plain.iter().zip(&glass).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(most <= Some(1), "{range:?}: {most:?}");
        scene.remove(pane);
    }
    Ok(())
}

#[test]
fn a_cloud_is_only_at_its_place() -> Result<()> {
    let mut stage = Stage::new(1)?;
    let mut scene = Scene::new();
    scene.add(block(Vec3::new(60., 60., 1.), at(0., 0., -8.))?);
    let cloud = |round, x: f32| Cloud {
        place: at(x, 0., 0.).into(),
        size: Vec3::new(3., 3., 3.),
        round,
        edge: 0.1,
        ..Default::default()
    };
    let clouds = vec![cloud(false, -2.5), cloud(true, 2.5), Cloud { density: 0., ..cloud(true, 0.) }];
    let mut view = view(Some(Air { density: 0., clouds, ..air() }));
    view.environment.sun = sun_from(Vec3::BACK);
    let picture = stage.draw(&scene, &view)?;
    let corner = 1.25;
    let [cube, ball] = [-2.5, 2.5].map(|x| [0., corner].map(|d| seen(&picture, &view, x + d, d, 0.)));
    assert!(cube.iter().all(|v| *v > 60) && ball[0] > 60 && ball[1] < 30, "{cube:?} {ball:?}");
    for (x, y) in [(0., 0.), (-5.5, 0.), (5.5, 0.), (-2.5, 3.), (2.5, -3.)] {
        assert_eq!(seen(&picture, &view, x, y, 0.), 0, "{x} {y}");
    }
    // Not when the camera is in the middle of it either.
    view.camera = at(-2.5, 0., 0.).into();
    assert!(seen(&stage.draw(&scene, &view)?, &view, -2.5, 0., -7.) > 40);
    Ok(())
}

/// Slanted, so that its edge crosses the cells, and as the camera goes by.
#[test]
fn a_beam_has_no_steps_and_does_not_crawl() -> Result<()> {
    let (scene, mut view) = slit_at(at(0., 0., 0.).rotated(Vec3::BACK, 0.12))?;
    view.environment.sun = sun_from(Vec3::new(1., 0.12, 0.));
    view.environment.range = AGX;
    // A cell has eight pixels here.
    let [width, height] = [1280, 720];
    let mut stage = Stage::large([1280, 720], 1)?;
    let mut pictures: Vec<Vec<u8>> = vec![];
    for i in 0..6 {
        view.camera = at(0.01 * i as f32, 0.004 * i as f32, 10.).into();
        let picture = stage.draw(&scene, &view)?;
        // Where the lower edge is in each column: on a line.
        let edge = |x: usize| {
            let level = |y: usize| f64::from(picture[y * width + x]);
            let y = (0..height - 1).rev().find(|y| level(*y) > 70.).unwrap();
            y as f64 + (level(y) - 70.) / (level(y) - level(y + 1))
        };
        let bends = (250..750).map(|x| (edge(x) - (edge(x - 40) + edge(x + 40)) / 2.).abs());
        let most = bends.fold(0., f64::max);
        assert!(most < 1.3, "{most} pixels beside its line");
        pictures.push(picture);
    }
    // Each pixel goes on changing as it did before. One hundredth of the grey values is what is hardly to be seen.
    for three in pictures.windows(3) {
        let [a, b, c] = [0, 1, 2].map(|i| three[i].iter().map(|v| i32::from(*v)));
        let most = a.zip(b).zip(c).map(|((a, b), c)| (a - 2 * b + c).abs()).enumerate();
        // The wall on the right has a hard edge.
        let most = most.filter(|(i, _)| i % width < 830).map(|(_, bend)| bend).max();
        assert!(most <= Some(3), "{most:?}");
    }
    Ok(())
}

#[test]
fn it_is_the_same_far_from_the_origin() -> Result<()> {
    let mut stage = Stage::new(1)?;
    let (scene, mut view) = slit()?;
    let place = |x: f64| Pose { origin: [x, 0., 0.], ..Pose::default() };
    let cloud = Cloud { place: place(0.), size: Vec3::splat(4.), ..Default::default() };
    view.environment.air.as_mut().unwrap().clouds = vec![cloud];
    let here = stage.draw(&scene, &view)?;
    let away = 1024. * 20_000.;
    let (scene, _) = slit_at(at(away as f32, 0., 0.))?;
    view.camera.origin[0] += away;
    view.environment.air.as_mut().unwrap().clouds = vec![Cloud { place: place(away), ..cloud }];
    assert!(here == stage.draw(&scene, &view)?);
    Ok(())
}

/// The air stands before the plain color of a view without a sky. A clear background is for a picture that something
/// else goes behind, and keeps being clear.
#[test]
fn a_view_needs_no_sky() -> Result<()> {
    let mut stage = Stage::new(1)?;
    let mut view = view(Some(Air { density: 1., ..air() }));
    view.environment.sun = sun_from(Vec3::BACK);
    view.environment.background = Color::rgb(0., 0., 0.);
    let scene = Scene::new();
    assert!(seen(&stage.draw(&scene, &view)?, &view, 0., 0., 0.) > 60);
    view.environment.background = Color::new(0., 0., 0., 0.);
    stage.draw(&scene, &view)?;
    assert!(stage.renderer.read_back(&stage.gpu)?.iter().all(|v| *v == 0));
    Ok(())
}

#[test]
fn nothing_is_made_without_it() -> Result<()> {
    let mut stage = Stage::new(1)?;
    let (mut scene, view) = slit()?;
    let grey = Standard { albedo: Color::rgb(0.5, 0.5, 0.5), ..Default::default() };
    scene.add(Node::from(cuboid(Vec3::ONE)?).material(Material::new(grey)));
    let clear = View { environment: Environment { air: None, ..view.environment.clone() }, ..view.clone() };
    let first = stage.draw(&scene, &clear)?;
    let made = stage.gpu.pipelines_made();
    assert!(first == stage.draw(&scene, &clear)? && stage.gpu.pipelines_made() == made && !stage.shows_air());
    // Neither does it leave anything behind, and equal views are equal pictures.
    let misty = stage.draw(&scene, &view)?;
    assert!(misty != first && stage.gpu.pipelines_made() > made && stage.shows_air());
    let made = stage.gpu.pipelines_made();
    assert!(first == stage.draw(&scene, &clear)? && !stage.shows_air());
    assert!(misty == stage.draw(&scene, &view)? && stage.gpu.pipelines_made() == made);

    let mut sealed = Stage::new(1)?;
    sealed.draw(&scene, &clear)?;
    sealed.renderer.finish_loading();
    let fault = sealed.draw(&scene, &view).unwrap_err();
    assert!(fault.cause.contains("air") && fault.fix.contains("preload_with"), "{fault}");

    let wrong = view_with(&view, Air { height: f32::NAN, ..air() });
    let fault = stage.draw(&scene, &wrong).unwrap_err();
    assert!(fault.cause.contains("height") && fault.fix.contains("finite"), "{fault}");
    Ok(())
}
fn view_with(view: &View, air: Air) -> View {
    View { environment: Environment { air: Some(air), ..view.environment.clone() }, ..view.clone() }
}
