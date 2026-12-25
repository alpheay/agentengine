//! Edges against the same picture with 64 times the pixels.
use agentengine_core::{Basis, Color, Result, Transform3D, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::{
    library::{Unshaded, cuboid},
    *,
};

const SIZE: u32 = 96;

fn draw(size: u32, samples: u32, smoothing: Smoothing) -> Result<Vec<f32>> {
    let gpu = Gpu::headless()?;
    let quality = Quality { size: [size; 2], samples, shadow_size: 64, smoothing, ..Default::default() };
    let mut renderer = Renderer::new(&gpu, "no folder", quality)?;
    let mut scene = Scene::new();
    let white = Material::new(Unshaded { albedo: Color::WHITE });
    let turn = |angle| Transform3D { basis: Basis::from_axis_angle(Vec3::BACK, angle), ..Transform3D::IDENTITY };
    // A bar that is almost level, and one that is thinner and steeper.
    scene.add(Node::from(cuboid(Vec3::new(3., 0.5, 0.1))?).material(white.clone()).at(turn(0.06)));
    scene.add(Node::from(cuboid(Vec3::new(3., 0.08, 0.1))?).material(white).at(turn(1.)));
    let mut view = View::default();
    view.camera.origin = [0., 0., 2.];
    view.environment.background = Color::rgb(0.1, 0.2, 0.4);
    renderer.draw(&gpu, &mut Graph::new(&gpu, 0)?, &scene, &view)?.0.wait(&gpu)?;
    Ok(renderer.read_back(&gpu)?.chunks(4).map(|p| f32::from(p[0])).collect())
}

#[test]
fn edges_come_near_to_a_picture_with_many_more_pixels() -> Result<()> {
    let large = draw(SIZE * 8, 1, Smoothing::Samples)?;
    let (n, m) = (SIZE as usize, SIZE as usize * 8);
    let mean = |x: usize, y: usize| (0..64).map(|i| large[(y * 8 + i / 8) * m + x * 8 + i % 8]).sum::<f32>() / 64.;
    let right: Vec<_> = (0..n * n).map(|i| mean(i % n, i / n)).collect();
    let error = |picture: &[f32]| {
        (picture.iter().zip(&right).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() / right.len() as f32).sqrt()
    };
    let rough = draw(SIZE, 1, Smoothing::Samples)?;
    let [none, soft, samples, best] = [
        error(&rough),
        error(&draw(SIZE, 1, Smoothing::Picture)?),
        error(&draw(SIZE, 4, Smoothing::Samples)?),
        error(&draw(SIZE, 4, Smoothing::Best)?),
    ];
    assert!(soft < 0.4 * none && samples < 0.4 * none && best <= 1.02 * samples, "{none} {soft} {samples} {best}");
    Ok(())
}

/// What is no edge keeps every bit, so letters in a texture stay sharp and nothing gets blurred twice.
#[test]
fn only_edges_change() -> Result<()> {
    let (rough, soft) = (draw(SIZE, 1, Smoothing::Samples)?, draw(SIZE, 1, Smoothing::Picture)?);
    let n = SIZE as usize;
    for i in n..n * (n - 1) {
        let near = [i - n, i - 1, i + 1, i + n];
        assert!(rough[i] == soft[i] || near.iter().any(|j| rough[*j] != rough[i]), "{} {}", i % n, i / n);
    }
    Ok(())
}
