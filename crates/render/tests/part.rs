//! A part of a picture, drawn on its own, shows what the whole picture shows there.
use agentengine_core::{Color, Result, Transform3D, Vec2, Vec3, Vec4};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::{
    library::{Standard, cuboid, plane, sphere},
    *,
};

const SIZE: [u32; 2] = [480, 320];
const CORNER: [u32; 2] = [290, 40];
const PART: [u32; 2] = [160, 120];

fn at(x: f32, y: f32, z: f32) -> Transform3D {
    Transform3D { origin: Vec3::new(x, y, z), ..Transform3D::IDENTITY }
}
fn colored(r: f64, g: f64, b: f64) -> Material {
    Material::new(Standard { albedo: Color::rgb(r, g, b), ..Default::default() })
}

#[test]
fn a_part_shows_what_the_whole_shows_there() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut scene = Scene::new();
    scene.add(Node::from(plane(Vec2::new(40., 40.))?).material(colored(0.6, 0.6, 0.6)));
    for i in 0..5 {
        let x = i as f32 * 1.5 - 3.;
        scene.add(Node::from(cuboid(Vec3::ONE)?).material(colored(0.8, 0.2 * f64::from(i), 0.2)).at(at(x, 0.5, -x)));
        scene.add(Node::from(sphere(0.4, 16)?).material(colored(0.2, 0.3, 0.9)).at(at(x, 1.6, 1.)));
        let light = Light { energy: 2., range: 4., ..Default::default() };
        scene.add(Node::from(light).at(at(x, 2.5, 0.)));
    }
    let place = Transform3D { origin: Vec3::new(1., 3., 7.), ..Transform3D::IDENTITY };
    let lens = |part: Vec4| Some(Material::new(library::Grade { vignette: 0.8, part, ..Default::default() }));
    let environment = Environment {
        ambient: Color::WHITE,
        ambient_energy: 0.3,
        occlusion: Some(Occlusion::default()),
        ..Default::default()
    };
    let view =
        View { camera: place.looking_at(Vec3::new(0., 1., 0.), Vec3::UP).into(), environment, ..Default::default() };
    let draw = |size: [u32; 2], view: &View| -> Result<Vec<u8>> {
        let quality = Quality { size, samples: 1, shadow_size: 64, ..Default::default() };
        let mut graph = Graph::new(&gpu, 0)?;
        let mut renderer = Renderer::new(&gpu, "no folder", quality)?;
        renderer.draw(&gpu, &mut graph, &scene, view)?.0.wait(&gpu)?;
        renderer.read_back(&gpu)
    };
    for projection in [Projection::Perspective { fov_y: 50. }, Projection::Orthographic { height: 7. }] {
        let with = |projection: Projection, part: Vec4| {
            let environment = Environment { lens: lens(part), ..view.environment.clone() };
            View { projection, environment, ..view.clone() }
        };
        let whole = draw(SIZE, &with(projection, Vec4::new(0., 0., 1., 1.)))?;
        let part = projection.part(SIZE.map(f64::from), CORNER.map(f64::from), PART.map(f64::from));
        let share = |a: [u32; 2], i: usize| a[i] as f32 / SIZE[i] as f32;
        let shares = Vec4::new(share(CORNER, 0), share(CORNER, 1), share(PART, 0), share(PART, 1));
        let seen = draw(PART, &with(part, shares))?;
        let mut others = 0;
        let mut colors = std::collections::BTreeSet::new();
        for y in 0..PART[1] {
            for x in 0..PART[0] {
                let a = 4 * ((CORNER[1] + y) * SIZE[0] + CORNER[0] + x) as usize;
                let b = 4 * (y * PART[0] + x) as usize;
                let far = (0..3).map(|i| whole[a + i].abs_diff(seen[b + i])).max().unwrap_or(0);
                others += u32::from(far > 12);
                colors.insert(seen[b] / 16);
            }
        }
        assert!(colors.len() > 4, "{projection:?} shows nothing");
        assert!(others < PART[0] * PART[1] / 100, "{projection:?}: {others} pixels are not the same");
    }
    Ok(())
}
