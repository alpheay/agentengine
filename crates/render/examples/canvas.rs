//! Synthetic HUD and dense manifest. Measure serial frames without readback.
use agentengine_canvas::*;
use agentengine_core::{Color, Fault, Rect2, Result, Vec2};
use agentengine_gpu::{Gpu, Graph, texture};
use agentengine_render::canvas::{CanvasPass, Layer};
use std::{path::Path, time::Instant};
use wgpu::{Extent3d, LoadOp, Operations, RenderPassColorAttachment, StoreOp, TextureFormat, TextureUsages};

const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const COUNT: usize = 300;
struct Scene {
    dense: bool,
    labels: Vec<(String, String)>,
    body: Font,
    display: Font,
}
impl Scene {
    fn record(&self, c: &mut Canvas) {
        c.clear();
        let cyan = Color::new(0.3, 0.85, 0.9, 1.);
        let style = StyleBox {
            fill: Color::new(0.08, 0.1, 0.13, 0.9),
            radius: [4.; 4],
            border: Color::new(0.2, 0.3, 0.4, 0.9),
            border_width: [1.; 4],
            corner_detail: 4,
            ..Default::default()
        };
        let v = Vec2::new;
        for (i, (name, value)) in self.labels.iter().enumerate() {
            let (p, size) = if self.dense {
                (v((i / 40 * 320 + 1) as f32, (i % 40 * 22 + 8) as f32), v(318., 21.))
            } else {
                (v(if i < 12 { 14. } else { 1266. }, (i % 12 * 68 + 36) as f32), v(320., 62.))
            };
            c.draw_style_box(&style, Rect2 { position: p, size });
            c.draw_circle(p + v(12., 10.), 4., cyan, true, -1., true);
            c.draw_string(self.body, p + v(24., 15.), name, Align::Left, 195., 14, WHITE);
            c.draw_string(self.display, p + v(220., 15.), value, Align::Right, 89., 14, cyan);
            let origin = p + v(20., size.y - 3.);
            c.draw_line(origin, origin + v(285., 0.), style.border, 2., false);
            c.draw_line(origin, origin + v((i * 47 % 285) as f32, 0.), cyan, 2., false);
            if self.dense {
                c.draw_line(p + v(217., 2.), p + v(217., 16.), style.border, 1., false);
                c.draw_arc(p + v(12., 10.), 7., -2., 1.3, 10, WHITE, 1., true);
                c.draw_rect(Rect2 { position: p + v(224., 5.), size: v(6., 7.) }, cyan, false, 1., false);
                c.draw_polyline(&[p + v(235., 10.), p + v(241., 13.), p + v(246., 6.)], WHITE, 1., true);
            } else {
                c.draw_polyline(
                    &[p + v(22., 44.), p + v(75., 23.), p + v(120., 41.), p + v(289., 26.)],
                    cyan,
                    1.5,
                    true,
                );
                c.draw_rect(Rect2 { position: p + v(16., 22.), size: v(290., 29.) }, style.border, false, 1., true);
                c.group(WHITE, Some([380. + (i % 4 * 208) as f64, 80. + (i / 4 * 139) as f64, 0.]));
                c.draw_arc(Vec2::ZERO, 15., 0., 5.4, 28, cyan, 1.5, true);
                c.draw_string(self.body, v(-54., 34.), value, Align::Center, 108., 16, WHITE);
                c.end_group();
            }
        }
    }
}
fn run(gpu: &Gpu, pass: &mut CanvasPass, fonts: &mut Fonts, scene: &Scene, width: u32, height: u32) -> Result<()> {
    let tex = texture(
        &gpu.device,
        "canvas benchmark",
        Extent3d { width, height, depth_or_array_layers: 1 },
        FORMAT,
        1,
        TextureUsages::RENDER_ATTACHMENT,
    );
    let view = tex.create_view(&Default::default());
    let mut graph = Graph::new(gpu, 1)?;
    let mut canvas = Canvas::default();
    let mut tess = Tessellator::default();
    let transform = canvas_transform(width, height);
    let mut samples = [[0.; COUNT]; 4];
    for frame in 0..COUNT + 40 {
        let start = Instant::now();
        scene.record(&mut canvas);
        let g = tess.tessellate(&canvas, transform, Some(fonts))?;
        let build = start.elapsed().as_secs_f64() * 1e3;
        pass.prepare(gpu, [width, height], &[Layer::new(g)], Some(fonts), |[x, y, _]| {
            Some(transform * Vec2::new(x as f32 + frame as f32 * 0.1, y as f32))
        })?;
        pass.draw(&mut graph.render(
            "canvas",
            &[Some(RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: Operations { load: LoadOp::Clear(wgpu::Color::BLACK), store: StoreOp::Store },
            })],
            None,
        ));
        let submission = graph.submit(gpu)?;
        let cpu = start.elapsed().as_secs_f64() * 1e3;
        gpu.wait(submission.index.clone())?;
        let wall = start.elapsed().as_secs_f64() * 1e3;
        let timings = submission.wait(gpu)?.ok_or_else(|| Fault::new("GPU timestamps unavailable"))?;
        if frame == 0 {
            println!(
                "{} {height}p, {} commands, {} vertices, {} batches",
                if scene.dense { "manifest" } else { "HUD" },
                canvas.commands.len(),
                g.vertices.len(),
                g.batches.len()
            );
        }
        if frame >= 40 {
            for (dst, ms) in samples.iter_mut().zip([build, cpu, timings.span_ms, wall]) {
                dst[frame - 40] = ms
            }
        }
    }
    for (label, mut data) in ["record+tessellate", "CPU through submit", "GPU pass", "wall"].into_iter().zip(samples) {
        data.sort_by(f64::total_cmp);
        println!("  {label} median {:.3} p95 {:.3} ms", data[COUNT / 2], data[COUNT * 95 / 100])
    }
    Ok(())
}
fn main() -> Result<()> {
    let gpu = Gpu::headless()?;
    println!("{:?}", gpu.adapter.get_info().name);
    let mut pass = CanvasPass::new(&gpu, FORMAT, 1)?;
    let mut book = FontBook::default();
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../canvas/fonts");
    let body = book.load(assets.join("inter.ttf"), 0)?;
    let display = book.load(assets.join("space-grotesk.ttf"), 0)?;
    let mut fonts = book.build()?;
    for dense in [false, true] {
        let labels = (0..if dense { 200 } else { 24 })
            .map(|i| (format!("Orbital relay {i:03} / Sector {}", i % 9), format!("{} km", i * 39 + 180)))
            .collect();
        let scene = Scene { dense, labels, body, display };
        for (w, h) in [(1920, 1080), (3840, 2160)] {
            run(&gpu, &mut pass, &mut fonts, &scene, w, h)?;
        }
    }
    Ok(())
}
