//! Light around something bright, however small it is.
use agentengine_core::{Color, Result, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::{
    library::{Grade, Unshaded, cuboid},
    *,
};

#[test]
fn a_light_of_a_few_pixels_gets_a_halo_that_is_as_wide_in_every_resolution() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut scene = Scene::new();
    let orange = Material::new(Unshaded { albedo: Color::rgb(3., 1.8, 0.6) });
    scene.add(Node::from(cuboid(Vec3::ONE * 0.02)?).material(orange));
    let picture = |renderer: &mut Renderer, halo: f32| -> Result<Vec<u8>> {
        let mut view = View { projection: Projection::Orthographic { height: 2.7 }, ..Default::default() };
        view.camera.origin = [0., 0., 2.];
        let grade = Grade { glow: 1., threshold: 0.92, halo, ..Default::default() };
        view.environment =
            Environment { lens: Some(Material::new(grade)), halo: halo > 0., ..view.environment.clone() };
        renderer.draw(&gpu, &mut Graph::new(&gpu, 0)?, &scene, &view)?.0.wait(&gpu)?;
        renderer.read_back(&gpu)
    };
    let mut near = vec![];
    for times in [1, 2] {
        let size = [480 * times, 270 * times];
        let quality = Quality { size, shadow_size: 64, ..Default::default() };
        let mut renderer = Renderer::new(&gpu, "no folder", quality)?;
        // How red it is so many pixels of the small picture to the right.
        let red = |bytes: &[u8], right: u32| bytes[(((size[1] + 1) * size[0] / 2 + right * times) * 4) as usize];
        let plain = picture(&mut renderer, 0.)?;
        let bright = picture(&mut renderer, 1.)?;
        assert_eq!(red(&plain, 8), 0, "the glow alone does not find it");
        let along = [4, 8, 16, 32].map(|right| red(&bright, right));
        assert!(along.is_sorted_by(|a, b| a > b) && along[1] > 5 && along[3] < 3, "{along:?}");
        assert!(plain == picture(&mut renderer, 0.)?, "switched off, everything is as before");
        near.push(i32::from(along[1]));
        // Also where the rows of the picture cannot be halved as often as its columns, it is round and in the middle.
        // The middle is a corner between four pixels.
        let around = |x: i32, y: i32| {
            let at = |size: u32, by: i32| size as i32 / 2 + by * times as i32 - i32::from(by < 0);
            bright[((at(size[1], y) * size[0] as i32 + at(size[0], x)) * 4) as usize]
        };
        for far in [6, 12, 20] {
            let all = [around(far, 0), around(-far, 0), around(0, far), around(0, -far)];
            assert!(all.iter().max().unwrap() - all.iter().min().unwrap() <= 6, "{size:?} {far}: {all:?}");
        }
    }
    assert!((near[0] - near[1]).abs() * 4 <= near[0], "{near:?}");
    Ok(())
}
