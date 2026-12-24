//! Figures look like ordinary meshes in the same shape.
use agentengine_core::{Basis, Quat, Result, Transform3D, Vec3, Vec4};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::library::{Standard, sphere};
use agentengine_render::*;

const SIZE: u32 = 96;

fn renderer(gpu: &Gpu) -> Result<Renderer> {
    Renderer::new(gpu, "no folder", Quality { size: [SIZE; 2], shadow_size: 256, samples: 1, ..Default::default() })
}

fn view() -> View {
    let mut view = View::default();
    view.camera.origin = [0., 0., 6.];
    view.environment.sun = Some(Directional {
        pose: Transform3D { basis: Quat::from_axis_angle(Vec3::RIGHT, -0.8).into(), origin: Vec3::ZERO }.into(),
        ..Default::default()
    });
    view.environment.shadows = Some(Shadows::default());
    view
}

fn draw(gpu: &Gpu, r: &mut Renderer, scene: &Scene) -> Result<Vec<u8>> {
    r.draw(gpu, &mut Graph::new(gpu, 0)?, scene, &view())?.0.wait(gpu)?;
    r.read_back(gpu)
}

/// The largest difference of a channel, and how many pixels differ by more than a few levels.
fn apart(a: &[u8], b: &[u8]) -> (u8, usize) {
    let gaps = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
    (gaps.clone().max().unwrap_or(0), gaps.filter(|gap| *gap > 8).count())
}

fn ball() -> Result<Mesh> {
    let mut surface = sphere(1., 16)?.surfaces()[0].clone();
    surface.tangents = surface.normals.iter().map(|n| Vec4::new(n.z, 0., -n.x, 1.)).collect();
    surface.material = Some(Material::new(Standard { roughness: 0.4, ..Default::default() }));
    Mesh::single(surface)
}

/// The upper half follows joint 1, the lower joint 0, and between them both.
fn halves(mesh: &Mesh) -> Bends {
    let upper = |p: &Vec3| (p.y * 2. + 0.5).clamp(0., 1.);
    let points = &mesh.surfaces()[0].positions;
    Bends {
        joints: vec![[0, 1, 0, 0]; points.len()],
        weights: points.iter().map(|p| [1. - upper(p), upper(p), 0., 0.]).collect(),
        // Grows at the right side.
        morphs: vec![points.iter().map(|p| (Vec3::new(p.x.max(0.), 0., 0.), Vec3::ZERO)).collect()],
    }
}

fn turned(axis: Vec3, angle: f64, origin: Vec3) -> Transform3D {
    Transform3D { basis: Quat::from_axis_angle(axis, angle).into(), origin }
}

#[test]
fn a_figure_looks_like_a_mesh_in_the_same_shape() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mesh = ball()?;
    let (mut a, mut b) = (renderer(&gpu)?, renderer(&gpu)?);
    let mut expected = Scene::new();
    let still = expected.add(mesh.clone());
    let mut scene = Scene::new();
    let figure = Skin::new(mesh.clone(), vec![halves(&mesh)], 2)?.figure();
    scene.add(figure.mesh());

    // At rest, and as a whole turned and squeezed: exactly what the transform of a node does.
    let squeezed = Transform3D {
        basis: Basis::from(Quat::from_axis_angle(Vec3::new(0.6, 0., 0.8), 1.))
            * Basis::from_scale(Vec3::new(1., 0.4, 0.7)),
        origin: Vec3::new(0.5, 0.3, 0.),
    };
    for place in [Transform3D::IDENTITY, squeezed] {
        figure.pose(&[place; 2], &[])?;
        expected[still].transform = place;
        let (one, two) = (draw(&gpu, &mut a, &scene)?, draw(&gpu, &mut b, &expected)?);
        assert_eq!(apart(&one, &two).1, 0, "{:?}", apart(&one, &two));
        assert!(one.chunks_exact(4).filter(|p| p[0] > 60).count() > 100, "something is to be seen");
    }

    // Bent and grown: a mesh with the vertices that the processor has worked out.
    figure.pose(&[Transform3D::IDENTITY, turned(Vec3::BACK, 0.6, Vec3::UP * 0.5)], &[0.8])?;
    let points = figure.mesh().points(0).into_owned();
    let mut shape = mesh.surfaces()[0].clone();
    shape.positions.clone_from(&points);
    shape.material = Some(Material::new(library::Unshaded::default()));
    let mut expected = Scene::new();
    expected.add(Mesh::single(shape)?);
    let mut flat = Scene::new();
    flat.add(Node {
        material_override: Some(Material::new(library::Unshaded::default())),
        ..Node::from(figure.mesh())
    });
    let (one, two) = (draw(&gpu, &mut a, &flat)?, draw(&gpu, &mut b, &expected)?);
    assert!(apart(&one, &two).1 <= 12, "{:?}", apart(&one, &two));

    let bounds = figure.bounds();
    let grown = agentengine_core::Aabb::new(bounds.position - Vec3::ONE * 1e-4, bounds.size + Vec3::ONE * 2e-4);
    assert!(points.iter().all(|p| grown.has_point(*p)), "{bounds:?} is around it");
    assert!(bounds.size.x < 4. && bounds.size.y < 4., "and not much larger: {bounds:?}");
    Ok(())
}

#[test]
fn poses_need_no_new_list_and_no_new_pipeline() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut r = renderer(&gpu)?;
    let mesh = ball()?;
    let skin = Skin::new(mesh.clone(), vec![halves(&mesh)], 2)?;
    r.load(
        &gpu,
        &{
            let mut scene = Scene::new();
            scene.add(mesh.clone());
            scene
        },
        &view(),
    )?;
    r.finish_loading();
    let pipelines = r.pipeline_count();

    // The first figure appears in the middle of the game.
    let mut scene = Scene::new();
    let figures: Vec<Figure> = (0..5).map(|_| skin.figure()).collect();
    let ids: Vec<NodeId> = figures.iter().map(|figure| scene.add(figure.mesh())).collect();
    let away = [turned(Vec3::UP, 0., Vec3::RIGHT * 100.); 2];
    figures.iter().try_for_each(|figure| figure.pose(&away, &[]))?;
    let empty = draw(&gpu, &mut r, &scene)?;
    let built = r.rebuilds();
    assert!(empty.chunks_exact(4).all(|p| p == &empty[..4]), "all are far away");

    // One comes into the picture by its pose alone.
    figures[3].pose(&[Transform3D::IDENTITY; 2], &[])?;
    let near = draw(&gpu, &mut r, &scene)?;
    assert_ne!(near, empty);
    figures[3].pose(&away, &[])?;
    figures[1].pose(&[Transform3D::IDENTITY; 2], &[])?;
    assert_eq!(draw(&gpu, &mut r, &scene)?, near, "each has its own pose and all the same shape");
    assert_eq!((r.rebuilds(), r.pipeline_count()), (built, pipelines));

    // An abandoned recording leaves nothing behind, and a new pose within one submission counts.
    let mut graph = Graph::new(&gpu, 0)?;
    r.record(&gpu, &mut graph, &scene, &view())?;
    graph.begin(&gpu);
    r.draw(&gpu, &mut graph, &scene, &view())?.0.wait(&gpu)?;
    assert_eq!(r.read_back(&gpu)?, near);

    // Places are used again.
    let bytes = r.mesh_bytes();
    for id in &ids[1..] {
        scene.remove(*id);
    }
    drop(figures);
    draw(&gpu, &mut r, &scene)?;
    let next: Vec<Figure> = (0..4).map(|_| skin.figure()).collect();
    for figure in &next {
        scene.add(figure.mesh());
    }
    let again = draw(&gpu, &mut r, &scene)?;
    assert_eq!(again, near);
    assert!(r.mesh_bytes() <= bytes, "{} after {bytes}", r.mesh_bytes());
    Ok(())
}

#[test]
fn lamps_and_copies_follow_a_figure() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut r = renderer(&gpu)?;
    let mesh = ball()?;
    let figure = Skin::new(mesh.clone(), vec![halves(&mesh)], 2)?.figure();
    let mut scene = Scene::new();
    scene.add(MultiMesh::new(figure.mesh(), vec![Instance::default()]));
    let lamp = scene.add(Light { range: 3., energy: 8., ..Default::default() });
    scene[lamp].transform.origin = Vec3::new(0., 0., 2.);
    let mut camera = view();
    camera.environment.sun = None;
    let mut draw = |scene: &Scene| -> Result<u64> {
        r.draw(&gpu, &mut Graph::new(&gpu, 0)?, scene, &camera)?.0.wait(&gpu)?;
        Ok(r.read_back(&gpu)?.iter().map(|v| u64::from(*v)).sum())
    };
    figure.pose(&[turned(Vec3::UP, 0., Vec3::RIGHT * 50.); 2], &[])?;
    let dark = draw(&scene)?;
    figure.pose(&[Transform3D::IDENTITY; 2], &[])?;
    let lit = draw(&scene)?;
    assert!(lit > dark + 50_000, "{lit} after {dark}");
    Ok(())
}

/// The shadow maps of lamps are kept between pictures, so each new pose has to be noticed.
#[test]
fn the_shadow_of_a_lamp_follows_a_limb() -> Result<()> {
    let gpu = Gpu::headless()?;
    // A flat arm that reaches to both sides, held by joint 1. The other half of it stays.
    let mut surface = library::cuboid(Vec3::new(2., 0.1, 0.5))?.surfaces()[0].clone();
    surface.material = Some(Material::new(Standard::default()));
    let mesh = Mesh::single(surface)?;
    let points = &mesh.surfaces()[0].positions;
    let joints = points.iter().map(|p| [u16::from(p.x > 0.), 0, 0, 0]).collect();
    let bends = Bends { joints, weights: vec![[1., 0., 0., 0.]; points.len()], ..Default::default() };
    let skin = Skin::new(mesh.clone(), vec![bends], 2)?;
    let floor = library::plane(agentengine_core::Vec2::ONE * 8.)?;
    let mut camera = View::default();
    camera.environment.ambient_energy = 0.1;
    // Down to the floor. The arm is above the camera, so only its shadow is to be seen.
    camera.camera =
        Transform3D { origin: Vec3::new(0., 1.5, 0.), basis: turned(Vec3::RIGHT, -1.5707, Vec3::ZERO).basis }.into();
    let picture = |r: &mut Renderer, scene: &Scene| -> Result<Vec<u8>> {
        r.draw(&gpu, &mut Graph::new(&gpu, 0)?, scene, &camera)?.0.wait(&gpu)?;
        r.read_back(&gpu)
    };
    for boxed in [false, true] {
        let figure = skin.figure();
        let mut scene = Scene::new();
        let ground = Material::new(Standard::default());
        scene.add(Node::from(floor.clone()).material(ground.clone()));
        let arm = scene.add(figure.mesh());
        scene[arm].transform.origin = Vec3::new(0., 2., 0.);
        // A box that somebody chose says nothing about the pose.
        scene[arm].bounds = boxed.then(|| agentengine_core::Aabb::new(Vec3::ONE * -3., Vec3::ONE * 6.));
        let lamp =
            scene.add(Node::from(Light { range: 8., energy: 6., ..Default::default() }).casts(LampShadow::default()));
        scene[lamp].transform.origin = Vec3::new(0., 3.5, 0.);

        let mut kept = renderer(&gpu)?;
        let mut last = picture(&mut kept, &scene)?;
        // The second pose has the same box as the first. The one after it goes far, and back.
        let axis = Vec3::new(0., 0., 1.);
        for (step, place) in [
            turned(axis, 0.7, Vec3::ZERO),
            turned(axis, -0.7, Vec3::ZERO),
            turned(Vec3::UP, 0.9, Vec3::ZERO),
            turned(Vec3::UP, 0.9, Vec3::RIGHT * 30.),
            turned(Vec3::UP, 0.4, Vec3::ZERO),
            turned(axis, 0.5, Vec3::ZERO),
        ]
        .into_iter()
        .enumerate()
        {
            figure.pose(&[Transform3D::IDENTITY, place], &[])?;
            match step {
                // Together with a new draw list, for something that no lamp reaches.
                2 | 3 => {
                    let other = scene.add(mesh.clone());
                    scene[other].transform.origin = Vec3::new(100. * step as f32, 0., 0.);
                }
                4 => scene[arm].transform.origin.x += 0.3,
                5 => {
                    let other = scene.add(mesh.clone());
                    scene[other].transform.origin = Vec3::new(1., 1.8, 1.);
                }
                _ => {}
            }
            let lists = kept.rebuilds();
            let now = picture(&mut kept, &scene)?;
            assert_eq!(kept.rebuilds() > lists, [2, 3, 5].contains(&step), "step {step}");
            let fresh = picture(&mut renderer(&gpu)?, &scene)?;
            assert_eq!(apart(&now, &fresh), (0, 0), "step {step}, boxed: {boxed}");
            assert!(apart(&now, &last).1 > 30, "the shadow of step {step} has moved, boxed: {boxed}");
            assert!(kept.lamps()?.redrawn > 0, "step {step}");
            // Nothing is drawn again for a pose that stays.
            assert_eq!(picture(&mut kept, &scene)?, now);
            assert_eq!(kept.lamps()?.redrawn, 0);
            last = now;
        }
    }
    Ok(())
}

#[test]
fn a_wrong_skin_or_pose_is_a_fault() -> Result<()> {
    let mesh = ball()?;
    let count = mesh.surfaces()[0].positions.len();
    let with = |joint, weight| Bends {
        joints: vec![[joint; 4]; count],
        weights: vec![[weight; 4]; count],
        ..Default::default()
    };
    assert!(Skin::new(mesh.clone(), vec![], 2).is_err());
    assert!(Skin::new(mesh.clone(), vec![with(2, 0.25)], 2).is_err());
    assert!(Skin::new(mesh.clone(), vec![with(0, f32::NAN)], 2).is_err());
    // Without weight it does not matter which joint is named.
    assert_eq!(Skin::new(mesh.clone(), vec![with(9, 0.)], 2)?.surfaces()[0].joints[0], [0; 4]);
    let skin = Skin::new(mesh.clone(), vec![with(1, 3.)], 2)?;
    assert!(Skin::new(skin.figure().mesh(), vec![with(1, 3.)], 2).is_err());
    let figure = skin.figure();
    assert!(figure.pose(&[Transform3D::IDENTITY], &[]).unwrap_err().to_string().contains("1 joints"));
    assert!(figure.pose(&[Transform3D::IDENTITY; 2], &[1.]).is_err());
    let broken = Transform3D { origin: Vec3::new(f32::NAN, 0., 0.), ..Transform3D::IDENTITY };
    assert!(figure.pose(&[broken; 2], &[]).is_err());
    Ok(())
}
