//! Smooth edges in the finished picture, see `smooth.wgsl`.
use super::{Gpu, Graph, OUTPUT, Quality, Result, Smoothing, at, materials::Programs, target};
use agentengine_gpu::{Pipeline, Pipelines, wgpu::*};
use std::{path::Path, sync::Arc};

/// Whether there is a step on the left side of a pixel and on the upper one.
const STEPS: TextureFormat = TextureFormat::Rg8Unorm;
const SHARES: TextureFormat = TextureFormat::Rgba8Unorm;

/// The pipelines, made once for all views.
pub struct Tools {
    /// For one sample and for several.
    steps: [RenderPipeline; 2],
    shares: RenderPipeline,
    mix: RenderPipeline,
    layouts: [BindGroupLayout; 3],
}

impl Tools {
    fn new(gpu: &Gpu, shaders: &Path) -> Result<Self> {
        let read = |binding| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::FRAGMENT,
            ty: BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: false },
                view_dimension: TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layouts = [&[read(0)][..], &[read(1)], &[read(0), read(1)]].map(|entries| {
            gpu.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("smoothing"), entries })
        });
        let path = shaders.join("smooth.wgsl");
        let mut list = Pipelines::default();
        for (name, pixel, group, format, sampled) in [
            ("steps", "steps", 0, STEPS, 0.),
            ("sampled", "steps", 0, STEPS, 1.),
            ("shares", "shares", 1, SHARES, 0.),
            ("mix", "mix_steps", 2, OUTPUT, 0.),
        ] {
            let layout = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("smoothing"),
                bind_group_layouts: &[Some(&layouts[group])],
                immediate_size: 0,
            });
            list.declare(name, &path, move |device, module, cache| {
                super::full_screen(device, module, cache, &layout, pixel, format, &[("SAMPLED", sampled)])
            })?;
        }
        list.load(gpu)?;
        let get = |name| -> Result<_> {
            match list.get(name)? {
                Pipeline::Render(pipeline) => Ok(pipeline.clone()),
                Pipeline::Compute(_) => unreachable!(),
            }
        };
        Ok(Self { steps: [get("steps")?, get("sampled")?], shares: get("shares")?, mix: get("mix")?, layouts })
    }
}

/// The pictures of one view.
pub struct Smooth {
    tools: Arc<Tools>,
    sampled: bool,
    /// The picture before.
    pub picture: TextureView,
    steps: TextureView,
    shares: TextureView,
    groups: [BindGroup; 3],
}

impl Smooth {
    pub fn new(gpu: &Gpu, programs: &mut Programs, shaders: &Path, quality: Quality) -> Result<Option<Self>> {
        if quality.smoothing == Smoothing::Samples {
            return Ok(None);
        }
        let tools = programs.smoothing(gpu, shaders)?;
        let [width, height] = quality.size;
        let make = |label, format| {
            let texture = gpu.device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            texture.create_view(&Default::default())
        };
        let (picture, steps, shares) = (make("rough", OUTPUT), make("steps", STEPS), make("shares", SHARES));
        let group = |i: usize, entries: &[BindGroupEntry]| {
            let layout = &tools.layouts[i];
            gpu.device.create_bind_group(&BindGroupDescriptor { label: Some("smoothing"), layout, entries })
        };
        let groups =
            [group(0, &[at(0, &picture)]), group(1, &[at(1, &steps)]), group(2, &[at(0, &picture), at(1, &shares)])];
        Ok(Some(Self { tools, sampled: quality.samples > 1, picture, steps, shares, groups }))
    }
    pub fn draw(&self, graph: &mut Graph, output: &TextureView) {
        let first = &self.tools.steps[usize::from(self.sampled)];
        for (label, view, pipeline, group) in [
            ("smoothing steps", &self.steps, first, &self.groups[0]),
            ("smoothing shares", &self.shares, &self.tools.shares, &self.groups[1]),
            ("smoothing", output, &self.tools.mix, &self.groups[2]),
        ] {
            let mut pass = graph.render(label, &[Some(target(view, LoadOp::Clear(Color::TRANSPARENT)))], None);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

impl Programs {
    /// The pipelines, made now if they are missing and it is not too late.
    pub fn smoothing(&mut self, gpu: &Gpu, shaders: &Path) -> Result<Arc<Tools>> {
        if let Some(tools) = &self.smooth {
            return Ok(tools.clone());
        }
        if self.sealed {
            return Err(agentengine_core::Fault::new("Unloaded smoothing in play")
                .fix("Give a Quality with this Smoothing to Renderer::preload_with before finish_loading."));
        }
        let tools = Arc::new(Tools::new(gpu, shaders)?);
        self.smooth = Some(tools.clone());
        Ok(tools)
    }
}
