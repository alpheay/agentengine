//! Less light from everywhere in corners and where things touch, see `occlusion.wgsl`.
//!
//! The light of a material needs the answer while it is drawn, and there is no depth before that. So the solid scene is
//! drawn once more at half the size, without colors and with one sample, which costs little: no pixel of it runs a
//! shader but those of surfaces with holes. The normals come from that depth.
use super::{Call, Frame, Gpu, Graph, Plan, Result, ScenePass, World, at, depth, materials::DEPTH, target};
use crate::{Cull, Depth, Environment, Occlusion, OcclusionQuality, Range};
use agentengine_gpu::{Pipeline, Pipelines, wgpu::*};
use std::path::Path;

/// Metres to the camera, from half of the size of the depth down to a 16th.
const DISTANCE: TextureFormat = TextureFormat::R32Float;
/// Light and distance, for `include/seen.wgsl`.
const SEEN: TextureFormat = TextureFormat::Rg16Float;
const LEVELS: u32 = 4;

/// The pipelines, made once for all views.
pub struct Tools {
    levels: ComputePipeline,
    measure: RenderPipeline,
    calm: [RenderPipeline; 2],
    layouts: [BindGroupLayout; 3],
}

impl Tools {
    pub fn new(gpu: &Gpu, shaders: &Path) -> Result<Self> {
        let entry = |binding, visibility, ty| BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let params = |stage| {
            let ty = BufferBindingType::Uniform;
            entry(0, stage, BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None })
        };
        let read = |binding, stage, sample_type| {
            let view_dimension = TextureViewDimension::D2;
            entry(binding, stage, BindingType::Texture { sample_type, view_dimension, multisampled: false })
        };
        let plain = TextureSampleType::Float { filterable: false };
        let (compute, pixel) = (ShaderStages::COMPUTE, ShaderStages::FRAGMENT);
        let mut first = vec![params(compute), read(1, compute, TextureSampleType::Depth)];
        first.extend((0..LEVELS).map(|level| {
            let (access, view_dimension) = (StorageTextureAccess::WriteOnly, TextureViewDimension::D2);
            entry(4 + level, compute, BindingType::StorageTexture { access, format: DISTANCE, view_dimension })
        }));
        let second = [params(pixel), read(1, pixel, TextureSampleType::Depth), read(2, pixel, plain)];
        let third = [params(pixel), read(3, pixel, plain)];
        let layouts = [&first[..], &second, &third].map(|entries| {
            gpu.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("occlusion"), entries })
        });
        let whole = |i: usize| {
            gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("occlusion"),
                bind_group_layouts: &[Some(&layouts[i])],
                immediate_size: 0,
            })
        };
        let path = shaders.join("occlusion.wgsl");
        let mut list = Pipelines::default();
        let layout = whole(0);
        list.declare("levels", &path, move |device, module, cache| {
            Pipeline::Compute(device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some("levels"),
                layout: Some(&layout),
                module,
                entry_point: Some("levels"),
                compilation_options: Default::default(),
                cache,
            }))
        })?;
        for (name, entry, layout, down) in
            [("measure", "measure", whole(1), 0.), ("rows", "calm", whole(2), 0.), ("columns", "calm", whole(2), 1.)]
        {
            list.declare(name, &path, move |device, module, cache| {
                super::full_screen(device, module, cache, &layout, entry, SEEN, &[("DOWN", down)])
            })?;
        }
        list.load(gpu)?;
        let render = |name| -> Result<_> {
            match list.get(name)? {
                Pipeline::Render(pipeline) => Ok(pipeline.clone()),
                Pipeline::Compute(_) => unreachable!(),
            }
        };
        let Pipeline::Compute(levels) = list.get("levels")? else { unreachable!() };
        Ok(Self {
            levels: levels.clone(),
            measure: render("measure")?,
            calm: [render("rows")?, render("columns")?],
            layouts,
        })
    }
}

/// The pictures of one view.
pub struct Shade {
    /// As large as the view, and not half of it.
    whole: bool,
    /// Of the smaller pictures.
    size: [u32; 2],
    /// The part of them that is used. It can end within the last pixel.
    used: [f32; 2],
    params: Buffer,
    raw: TextureView,
    between: TextureView,
    pub seen: TextureView,
    groups: [BindGroup; 4],
}

impl Shade {
    fn new(gpu: &Gpu, tools: &Tools, view: [u32; 2], whole: bool) -> Self {
        let device = &gpu.device;
        let size = if whole { view } else { view.map(|n| n.div_ceil(2)) };
        let make = |label, [width, height]: [u32; 2], format, mips, usage| {
            device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: mips,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: usage | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let all = |texture: &Texture| texture.create_view(&Default::default());
        let drawn = TextureUsages::RENDER_ATTACHMENT;
        let raw = all(&make("occlusion depth", size, DEPTH, 1, drawn));
        // Every level ends with a whole pixel.
        let padded = size.map(|n| n.next_multiple_of(1 << LEVELS) / 2);
        let distances = make("occlusion distance", padded, DISTANCE, LEVELS, TextureUsages::STORAGE_BINDING);
        let between = all(&make("occlusion between", size, SEEN, 1, drawn));
        let seen = all(&make("occlusion", size, SEEN, 1, drawn));
        let params = device.create_buffer(&BufferDescriptor {
            label: Some("occlusion"),
            size: size_of::<[f32; 16]>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let levels: Vec<_> = (0..LEVELS)
            .map(|base_mip_level| {
                let one = TextureViewDescriptor { base_mip_level, mip_level_count: Some(1), ..Default::default() };
                distances.create_view(&one)
            })
            .collect();
        let distances = all(&distances);
        let numbers = || BindGroupEntry { binding: 0, resource: params.as_entire_binding() };
        let group = |i: usize, entries: &[BindGroupEntry]| {
            let layout = &tools.layouts[i];
            device.create_bind_group(&BindGroupDescriptor { label: Some("occlusion"), layout, entries })
        };
        let mut first = vec![numbers(), at(1, &raw)];
        first.extend(levels.iter().enumerate().map(|(i, view)| at(4 + i as u32, view)));
        let groups = [
            group(0, &first),
            group(1, &[numbers(), at(1, &raw), at(2, &distances)]),
            group(2, &[numbers(), at(3, &seen)]),
            group(2, &[numbers(), at(3, &between)]),
        ];
        let used = view.map(|n| if whole { n as f32 } else { n as f32 * 0.5 });
        Self { whole, size, used, params, raw, between, seen, groups }
    }
    fn write(&self, gpu: &Gpu, wanted: &Occlusion, open: bool, frame: &Frame) {
        let clip = &frame.clip;
        let [slices, steps] = match wanted.quality {
            OcclusionQuality::Low => [1., 3.],
            OcclusionQuality::Medium => [2., 4.],
            OcclusionQuality::High => [3., 5.],
        };
        let [width, height] = self.used;
        let numbers: [f32; 16] = [
            width,
            height,
            1. / clip[0][0],
            1. / clip[1][1],
            clip[2][2],
            clip[2][3],
            clip[3][2],
            clip[3][3],
            wanted.radius,
            0.25 * height,
            // The measure alone gives too much light: it knows nothing of what is further away than the radius.
            1.5 * wanted.strength,
            slices,
            steps,
            f32::from(open),
            clip[2][0] - clip[3][0],
            clip[2][1] - clip[3][1],
        ];
        gpu.queue.write_buffer(&self.params, 0, bytemuck::cast_slice(&numbers));
    }
}

impl ScenePass {
    /// Make the pictures that this view needs now, or let go of them.
    pub(super) fn shade(&mut self, gpu: &Gpu, environment: &Environment, frame: &Frame) {
        let wanted = environment.occlusion.filter(Occlusion::is_on).zip(self.occlusion.clone());
        let whole = wanted.as_ref().map(|(o, _)| o.quality == OcclusionQuality::High);
        if whole != self.shade.as_ref().map(|s| s.whole) {
            self.shade =
                wanted.as_ref().zip(whole).map(|((_, tools), w)| Shade::new(gpu, tools, [self.width, self.height], w));
            self.relight();
        }
        if let (Some(shade), Some((wanted, _))) = (&self.shade, wanted) {
            shade.write(gpu, &wanted, matches!(environment.range, Range::Scene { .. }), frame);
        }
    }
    pub(super) fn occlude(&self, graph: &mut Graph, plan: &Plan) {
        let (Some(shade), Some(tools)) = (&self.shade, &self.occlusion) else { return };
        let draw = |graph: &mut Graph, label, view, pipeline: &RenderPipeline, group| {
            let mut pass = graph.render(label, &[Some(target(view, LoadOp::Clear(Color::WHITE)))], None);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        };
        if self.skips("occlusion") {
            graph.render("occlusion", &[Some(target(&shade.seen, LoadOp::Clear(Color::WHITE)))], None);
            return;
        }
        {
            let depth = depth(&shade.raw, LoadOp::Clear(0.), StoreOp::Store);
            let mut pass = graph.render("occlusion depth", &[], Some(depth));
            let [width, height] = shade.used;
            pass.set_viewport(0., 0., width, height, 0., 1.);
            pass.set_bind_group(0, &self.frame_groups[if shade.whole { 0 } else { 4 }], &[]);
            self.depths(&mut pass, &plan.opaque);
        }
        {
            let mut pass = graph.compute("occlusion distance");
            pass.set_pipeline(&tools.levels);
            pass.set_bind_group(0, &shade.groups[0], &[]);
            let [x, y] = shade.size.map(|n| n.div_ceil(16));
            pass.dispatch_workgroups(x, y, 1);
        }
        let [rows, columns] = &tools.calm;
        draw(graph, "occlusion", &shade.seen, &tools.measure, &shade.groups[1]);
        draw(graph, "occlusion filter", &shade.between, rows, &shade.groups[2]);
        draw(graph, "occlusion filter", &shade.seen, columns, &shade.groups[3]);
    }
    /// Only the depth of what is solid.
    fn depths(&self, pass: &mut RenderPass, calls: &[Call]) {
        let Some(plain) = &self.materials.plain_depth else { return };
        let (mut current, mut group, mut page) = (None, None, None);
        for call in calls {
            let state = &self.materials.kinds[call.kind].state;
            if state.depth != Depth::Write || state.no_shadow {
                continue;
            }
            let own = self.materials.depth[call.kind].as_ref();
            let side = match state.cull {
                Cull::Back => 0,
                Cull::Front => 1,
                Cull::None => 2,
            };
            let next = if own.is_some() { (Some(call.kind), 0) } else { (None, side) };
            if current != Some(next) {
                pass.set_pipeline(own.unwrap_or(&plain[side]));
                current = Some(next);
            }
            if own.is_some() && group != Some((call.group, call.row)) {
                self.material(pass, call);
                group = Some((call.group, call.row));
            }
            if page != Some(call.page) {
                World::bind(&self.world, pass, call.page);
                page = Some(call.page);
            }
            self.issue(pass, call);
        }
    }
}
