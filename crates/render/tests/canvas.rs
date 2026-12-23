use agentengine_canvas::{Canvas, Fonts, Tessellator, WHITE, draw};
use agentengine_core::{Rect2, Transform2D, Vec2};
use agentengine_gpu::{Gpu, Graph, texture};
use agentengine_render::canvas::{CanvasPass, Layer};
use wgpu::*;

type Check<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
fn read(gpu: &Gpu, canvas: &CanvasPass, width: u32, height: u32) -> Check<Vec<u8>> {
    let mut graph = Graph::new(gpu, 1)?;
    let size = Extent3d { width, height, depth_or_array_layers: 1 };
    let target = texture(
        &gpu.device,
        "canvas test",
        size,
        FORMAT,
        1,
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
    );
    let view = target.create_view(&Default::default());
    canvas.draw(&mut graph.render(
        "canvas",
        &[Some(RenderPassColorAttachment {
            view: &view,
            resolve_target: None,
            depth_slice: None,
            ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store },
        })],
        None,
    ));
    let pitch = (width * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&BufferDescriptor {
        label: None,
        size: u64::from(pitch) * u64::from(height),
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    graph.encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout { bytes_per_row: Some(pitch), ..Default::default() },
        },
        size,
    );
    let frame = graph.submit(gpu)?;
    let bytes = gpu.map_read(&buffer, frame.index)?;
    Ok(bytes.chunks_exact(pitch as usize).flat_map(|row| row[..width as usize * 4].iter().copied()).collect())
}
#[test]
fn moving_groups_and_clamped_scissors() -> Check {
    let gpu = Gpu::headless()?;
    let mut pass = CanvasPass::new(&gpu, FORMAT, 1)?;
    let mut c = Canvas::default();
    let rect = Rect2 { position: Vec2::ZERO, size: Vec2::splat(4.) };
    let anchor = [1e10, 2., 3.];
    c.group(WHITE, Some(anchor));
    c.clip(Some(Rect2 { position: Vec2::splat(-1.), size: Vec2::splat(3.) }));
    draw!(c, draw_rect(rect, WHITE));
    c.end_group();
    c.clip(Some(Rect2 { position: Vec2::splat(8.), size: Vec2::splat(10.) }));
    draw!(c, draw_rect(rect, WHITE));
    let mut a = Tessellator::default();
    let mut b = Tessellator::default();
    let marker = a.tessellate(&c, Transform2D::IDENTITY, None)?;
    c.clear();
    draw!(c, draw_rect(Rect2 { position: Vec2::ZERO, size: Vec2::ONE }, WHITE));
    let overlay = b.tessellate(&c, Transform2D::IDENTITY, None)?;
    // Use an exact UNORM8 step. At 0.5 the blend is halfway between 127 and 128.
    let layers = [
        Layer { opacity: 128. / 255., ..Layer::new(marker) },
        Layer { offset: Vec2::new(3., 0.), ..Layer::new(overlay) },
    ];
    for delta in [0, 3] {
        pass.prepare(&gpu, [4, 4], &layers, None, |world| {
            assert_eq!(world, anchor);
            Some(Vec2::splat(delta as f32))
        })?;
        let pixels = read(&gpu, &pass, 4, 4)?;
        for y in 0..4 {
            for x in 0..4 {
                let expected = if (x, y) == (3, 0) {
                    255
                } else if (delta..delta + 2).contains(&x) && (delta..delta + 2).contains(&y) {
                    128
                } else {
                    0
                };
                assert_eq!(pixels[(4 * y + x) * 4], expected);
            }
        }
    }
    Ok(())
}

#[test]
fn new_glyphs_in_place_and_on_a_second_layer() -> Check {
    let gpu = Gpu::headless()?;
    let mut pass = CanvasPass::new(&gpu, FORMAT, 1)?;
    let mut fonts = Fonts::new()?;
    let face = fonts.load(concat!(env!("CARGO_MANIFEST_DIR"), "/../canvas/fonts/inter.ttf"), 0)?;
    let mut c = Canvas::default();
    let mut t = Tessellator::default();
    let mut old = Tessellator::default();
    let baseline = Vec2::new(0., 20.);
    draw!(c, draw_string(face, baseline, "A"));
    let first = old.tessellate(&c, Transform2D::IDENTITY, Some(&mut fonts))?;
    for i in 0..3 {
        if i == 1 {
            draw!(c, draw_string(face, Vec2::new(18., 20.), "B"))
        }
        if i == 2 {
            c.text_options.oversampling = 2.;
            draw!(c, draw_string(face, Vec2::new(36., 20.), "C"));
        }
        let g = t.tessellate(&c, Transform2D::IDENTITY, Some(&mut fonts))?;
        assert_eq!(g.batches.len(), 1);
        assert_eq!(fonts.atlases.len(), if i == 2 { 2 } else { 1 });
        pass.prepare(&gpu, [64, 32], &[Layer::new(g)], Some(&mut fonts), |_| None)?;
        assert!(fonts.atlases.iter().all(|page| page.dirty.is_empty()));
        let pixels = read(&gpu, &pass, 64, 32)?;
        let mut cpu = vec![0; pixels.len()];
        agentengine_canvas::rasterize(g, 64, 32, &mut cpu, &fonts.atlases, |_| None)?;
        for (gpu, cpu) in pixels.chunks_exact(4).zip(cpu.chunks_exact(4)) {
            assert!(gpu[0].abs_diff(cpu[0]) <= 1);
        }
    }
    fonts.begin_frame(1.5, &[]);
    assert!(pass.prepare(&gpu, [64, 32], &[Layer::new(first)], Some(&mut fonts), |_| None).is_err());
    Ok(())
}
