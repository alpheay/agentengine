//! A ship of 124,005 parts, culled and drawn on the GPU. Writes `ship.png` and prints the frame times.
mod scene;
use agentengine_core::{Fault, Result};
use agentengine_gpu::{Gpu, Graph, Target, texture};
use agentengine_render::instances::*;
use agentengine_testkit::Image;
use std::{path::Path, time::Instant};
use wgpu::{
    Color, Extent3d, LoadOp, Operations, RenderPassDepthStencilAttachment, StoreOp, TextureUsages, TextureView,
};

const FRAMES: usize = 600;
type Sample = [f64; 7];
struct Bench {
    gpu: Gpu,
    renderer: Renderer,
    ship: Instances,
    graph: Graph,
    target: Target,
    atlas: TextureView,
}
impl Bench {
    fn new(gpu: Gpu, set: &MeshSet, parts: &[Part], materials: &Materials) -> Result<Self> {
        let formats = Formats::default();
        let renderer = Renderer::new(&gpu, formats, set, materials, Path::new("shaders"))?;
        let ship = Instances::new(&gpu, &renderer, parts)?;
        let graph = Graph::new(&gpu, 4)?;
        let target = Target::new(&gpu, 1920, 1080, 4)?;
        let atlas = texture(
            &gpu.device,
            "shadow atlas",
            Extent3d { width: scene::SIZE, height: scene::SIZE, depth_or_array_layers: 1 },
            formats.shadow,
            1,
            TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        Ok(Self { gpu, renderer, ship, graph, target, atlas })
    }
    fn frame(&mut self, views: &[View]) -> Result<Sample> {
        let start = Instant::now();
        let ready = self.ship.prepare(&self.gpu, &self.renderer, &mut self.graph, views, &self.atlas)?;
        for (i, name) in ["near", "far"].into_iter().enumerate() {
            let mut pass = self.graph.render(
                name,
                &[],
                Some(RenderPassDepthStencilAttachment {
                    view: &self.atlas,
                    depth_ops: Some(Operations {
                        load: if i == 0 { LoadOp::Clear(0.) } else { LoadOp::Load },
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
            );
            let size = scene::SIZE;
            pass.set_viewport(0., (i as u32 * size / 2) as f32, size as f32, size as f32 / 2., 0., 1.);
            pass.set_scissor_rect(0, i as u32 * size / 2, size, size / 2);
            ready.draw(&mut pass, i + 1, Set::Shadow)?;
        }
        {
            let mut pass = self.graph.render(
                "ship",
                &[Some(self.target.color_attachment(Color { r: 0.004, g: 0.008, b: 0.019, a: 1. }))],
                Some(self.target.depth_attachment(0.)),
            );
            ready.draw(&mut pass, 0, Set::Opaque)?;
            ready.draw(&mut pass, 0, Set::Blended)?;
        }
        let frame = self.graph.submit(&self.gpu)?;
        let cpu = start.elapsed().as_secs_f64() * 1e3;
        self.gpu.wait(frame.index.clone())?;
        let wall = start.elapsed().as_secs_f64() * 1e3;
        let t = frame.wait(&self.gpu)?.ok_or_else(|| Fault::new("GPU timestamps unavailable"))?;
        if t.passes.len() != 4 || t.span_ms <= 0. || t.passes.iter().any(|p| p.1 <= 0.) {
            return Err(Fault::new(format!("Invalid GPU timing {t:?}")));
        }
        Ok([wall, cpu, t.span_ms, t.passes[0].1, t.passes[1].1, t.passes[2].1, t.passes[3].1])
    }
    fn capture(&mut self, views: &[View]) -> Result<Image> {
        self.frame(views)?;
        Ok(Image { width: 1920, height: 1080, rgba: self.target.read_back(&self.gpu)? })
    }
    fn run(&mut self, views: &[View; 3]) -> Result<()> {
        let start = Instant::now();
        while start.elapsed().as_secs_f64() < 1.0 {
            self.frame(views)?;
        }
        let mut times = (0..FRAMES).map(|_| self.frame(views)).collect::<Result<Vec<_>>>()?;
        for (k, label) in ["wall", "cpu", "gpu", "cull", "near", "far", "main"].iter().enumerate() {
            times.sort_unstable_by(|a, b| a[k].total_cmp(&b[k]));
            print!(" {label}={:.3}/{:.3}", times[FRAMES / 2][k], times[FRAMES * 99 / 100][k]);
        }
        println!(" ms, median and 99 percent");
        Ok(())
    }
}

fn main() -> Result<()> {
    let gpu = Gpu::headless()?;
    println!("{:?}", gpu.adapter.get_info());
    let quick = std::env::args().any(|s| s == "--quick");
    let mut bench = Bench::new(gpu, &scene::meshes(), &scene::ship(), &scene::materials())?;
    for (cockpit, name) in [(false, "ship.png"), (true, "ship-close.png")] {
        let mut views = scene::with_splits(scene::camera(cockpit, 2));
        let picture = bench.capture(&views)?;
        picture.write_png(name)?;
        println!("{name}: {} triangles", bench.ship.triangles(&bench.gpu, 0)?);
        // Rejecting what other parts enclose must not change a pixel.
        views.iter_mut().for_each(|v| v.mode = 3);
        if picture.mismatches(&bench.capture(&views)?)? != 0 {
            return Err(Fault::new("The ship looks different without its enclosed parts"));
        }
        if !quick {
            bench.run(&views)?;
        }
    }
    Ok(())
}
