//! Air that one can see, see `air.wgsl`: a grid in front of the camera, from which every surface, the sky and a guest
//! look up what the air before them does with their light. It uses the shadow maps and the lamps as they are.
use super::{Gpu, Graph, Result, ScenePass, View, at, linear, materials::buffer_entry};
use crate::{Air, AirQuality, Environment, pose::*};
use agentengine_gpu::{Pipeline, Pipelines, wgpu::*};
use bytemuck::{Pod, Zeroable};
use std::path::Path;

const FORMAT: TextureFormat = TextureFormat::Rgba16Float;
/// How far the grid reaches, in metres. It is always the same, or everything in the air would crawl when it changes.
const END: f64 = 160.;
/// Up to about here all slices are as thick as the first. Then they grow with the distance.
const EVEN: f64 = 3.;
/// `MOST_CLOUDS` in the shader.
const CLOUDS: usize = 64;

/// `AirNumbers` in `include/frame.wgsl`.
#[derive(Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct Numbers {
    depth: [f32; 4],
    sun: [f32; 3],
    density: f32,
    sun_way: [f32; 3],
    scatter: f32,
    color: [f32; 3],
    thinner: f32,
    behind: [f32; 3],
    height: f32,
}
impl Numbers {
    pub fn new(env: &Environment, view: &View, origin: V3) -> Self {
        let Some(air) = &env.air else { return Self::default() };
        // Of two lights that shine the same way the soft shaders take the color of `fill` and the shadow of `sun`.
        let way = |l: &crate::Directional| normalize(l.pose.orthonormal().axes[2]);
        let lights = [env.sun.as_ref(), env.fill.as_ref()].map(|l| l.map(|l| (way(l), linear3(l.color, l.energy))));
        let (way, sun) = match lights {
            [Some((way, a)), Some((other, b))] if dot(way, other) > 0.999 => {
                (way, std::array::from_fn(|i| a[i] + b[i]))
            }
            [Some(sun), _] | [None, Some(sun)] => sun,
            [None, None] => ([0., 1., 0.], [0.; 3]),
        };
        let power = std::f32::consts::PI;
        let [r, g, b, _] = env.background.to_array();
        // Up to the end of the fog, and further if that lets something through.
        let reach = env.fog.map_or(1e6, |fog| fog.end / fog.density.clamp(1e-3, 1.));
        Self {
            depth: [(1. / EVEN) as f32, (1. / (1. + END / EVEN).log2()) as f32, END as f32, reach],
            sun: sun.map(|v| v * power),
            density: air.density.max(0.),
            sun_way: view.pose.inverse().turn(way).map(|v| v as f32),
            scatter: air.scatter.clamp(-0.95, 0.95),
            color: linear3(air.color, 1.),
            thinner: if air.height > 0. { 1. / air.height } else { 0. },
            behind: [r, g, b],
            height: (view.pose.origin[1] + origin[1] - f64::from(air.floor)) as f32,
        }
    }
}
fn linear3(color: agentengine_core::Color, energy: f32) -> [f32; 3] {
    linear(color.to_array(), energy)
}

#[derive(Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
struct Row {
    to_own: [[f32; 4]; 3],
    color: [f32; 3],
    density: f32,
    ball: [f32; 4],
    edge: f32,
    round: f32,
    pad: [f32; 2],
}
/// `Room` in the shader.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Head {
    lamps: u32,
    clouds: u32,
    amount: f32,
    lamp_strength: f32,
}

/// The pipelines, made once for all views.
pub struct Tools {
    /// Of the light in each cell, and of the way to it.
    light: ComputePipeline,
    gather: ComputePipeline,
    /// What of the groups 0 and 2 of a scene they need, and their own.
    frame: BindGroupLayout,
    shadows: BindGroupLayout,
    own: [BindGroupLayout; 2],
}

impl Tools {
    pub fn new(gpu: &Gpu, shaders: &Path, smoke: bool) -> Result<Self> {
        let entry = |binding, ty| BindGroupLayoutEntry { binding, visibility: ShaderStages::COMPUTE, ty, count: None };
        let buffer =
            |binding, ty| BindGroupLayoutEntry { visibility: ShaderStages::COMPUTE, ..buffer_entry(binding, ty) };
        let read = |binding, sample_type, view_dimension| {
            entry(binding, BindingType::Texture { sample_type, view_dimension, multisampled: false })
        };
        let layout = |entries: &[_]| {
            gpu.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("air"), entries })
        };
        let storage = BufferBindingType::Storage { read_only: true };
        let frame = layout(&[
            buffer(0, BufferBindingType::Uniform),
            buffer(1, storage),
            entry(6, BindingType::Sampler(SamplerBindingType::Filtering)),
            buffer(14, storage),
            buffer(15, storage),
        ]);
        let map = |binding| read(binding, TextureSampleType::Depth, TextureViewDimension::D2);
        let smooth = |binding| read(binding, TextureSampleType::Float { filterable: true }, TextureViewDimension::D2);
        let compare = entry(1, BindingType::Sampler(SamplerBindingType::Comparison));
        let shadows = layout(&[map(0), compare, map(3), smooth(6), smooth(7)]);
        let constants: &'static [_] = if smoke { &[("SMOKE", 1.)] } else { &[] };
        let (access, view_dimension) = (StorageTextureAccess::WriteOnly, TextureViewDimension::D3);
        let made = [
            buffer(0, BufferBindingType::Uniform),
            entry(1, BindingType::StorageTexture { access, format: FORMAT, view_dimension }),
        ];
        let cells = read(2, TextureSampleType::Float { filterable: true }, TextureViewDimension::D3);
        let own = [layout(&made), layout(&[made[0], made[1], cells])];
        let mut list = Pipelines::default();
        for (name, groups) in [
            ("light", vec![Some(&frame), Some(&own[0]), Some(&shadows)]),
            ("gather", vec![Some(&frame), Some(&own[1])]),
        ] {
            let layout = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("air"),
                bind_group_layouts: &groups,
                immediate_size: 0,
            });
            list.declare(name, shaders.join("air.wgsl"), move |device, module, cache| {
                Pipeline::Compute(device.create_compute_pipeline(&ComputePipelineDescriptor {
                    label: Some(name),
                    layout: Some(&layout),
                    module,
                    entry_point: Some(name),
                    compilation_options: PipelineCompilationOptions { constants, ..Default::default() },
                    cache,
                }))
            })?;
        }
        list.load(gpu)?;
        let made = |name| -> Result<_> {
            let Pipeline::Compute(pipeline) = list.get(name)? else { unreachable!() };
            Ok(pipeline.clone())
        };
        Ok(Self { light: made("light")?, gather: made("gather")?, frame, shadows, own })
    }
}

/// The grid of one view.
pub struct Room {
    quality: AirQuality,
    cells: [u32; 3],
    numbers: Buffer,
    pub seen: TextureView,
    own: [BindGroup; 2],
    /// The groups of the scene. None after one of their parts was replaced.
    scene: Option<[BindGroup; 2]>,
    /// There is no air in this picture, so nobody has to find out how bright it is.
    empty: bool,
}

impl Room {
    fn new(gpu: &Gpu, tools: &Tools, quality: AirQuality) -> Self {
        let cells = match quality {
            AirQuality::Low => [128, 72, 48],
            AirQuality::Medium => [160, 90, 64],
            AirQuality::High => [256, 144, 96],
        };
        let usage = TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING;
        let light = volume(&gpu.device, "air light", cells, usage);
        // It holds what is at the corners of the cells.
        let seen = volume(&gpu.device, "air", cells.map(|n| n + 1), usage);
        let numbers = gpu.device.create_buffer(&BufferDescriptor {
            label: Some("air"),
            size: (size_of::<Head>() + CLOUDS * size_of::<Row>()) as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = |i: usize, views: &[BindGroupEntry]| {
            let mut entries = vec![BindGroupEntry { binding: 0, resource: numbers.as_entire_binding() }];
            entries.extend_from_slice(views);
            let layout = &tools.own[i];
            gpu.device.create_bind_group(&BindGroupDescriptor { label: Some("air"), layout, entries: &entries })
        };
        let own = [group(0, &[at(1, &light)]), group(1, &[at(1, &seen), at(2, &light)])];
        Self { quality, cells, numbers, seen, own, scene: None, empty: true }
    }
    /// The nearest clouds in the picture. An `amount` of 0 leaves out the air, to find out what it costs.
    fn write(&mut self, gpu: &Gpu, air: &Air, view: &View, origin: V3, lamps: usize, amount: f32) {
        let planes = view.frustum(view.near, view.far.min(END).max(view.near * 2.)).planes;
        let to_view = view.pose.inverse();
        let mut rows: Vec<_> = air
            .clouds
            .iter()
            .filter_map(|cloud| {
                let half = cloud.size.to_array().map(|v| f64::from(v) * 0.5);
                let place = cloud.place.relative(origin);
                let place = Pose { axes: std::array::from_fn(|i| scale(place.axes[i], half[i])), ..place };
                let radius = place.axes.iter().map(|a| dot(*a, *a)).sum::<f64>().sqrt();
                let middle = place.origin;
                let there = cloud.density > 0. && planes.iter().all(|p| dot(p.normal, middle) < p.d + radius);
                let own = inverse(&to_view.mul(&place)).filter(|_| there)?;
                let [x, y, z] = to_view.apply(middle);
                let far = (length([x, y, z]) - radius).max(0.);
                let row = Row {
                    to_own: own,
                    color: linear3(cloud.color, 1.),
                    density: cloud.density,
                    ball: [x, y, z, radius].map(|v| v as f32),
                    edge: cloud.edge.clamp(0.01, 1.),
                    round: f32::from(u8::from(cloud.round)),
                    pad: [0.; 2],
                };
                Some((far, row))
            })
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        let rows: Vec<_> = rows.into_iter().take(CLOUDS).map(|(_, row)| row).collect();
        self.empty = amount == 0. || (air.density <= 0. && rows.is_empty());
        let amount = if self.empty { 0. } else { amount };
        let head = Head { lamps: lamps as u32, clouds: rows.len() as u32, amount, lamp_strength: air.lamps.max(0.) };
        gpu.queue.write_buffer(&self.numbers, 0, bytemuck::bytes_of(&head));
        gpu.queue.write_buffer(&self.numbers, size_of::<Head>() as u64, bytemuck::cast_slice(&rows));
    }
}

/// The rows of the way back. None for something flat.
fn inverse(place: &Pose) -> Option<[[f32; 4]; 3]> {
    let [x, y, z] = place.axes;
    let whole = dot(x, cross(y, z));
    let rows = [cross(y, z), cross(z, x), cross(x, y)].map(|row| scale(row, 1. / whole));
    let rows = rows.map(|r| [r[0], r[1], r[2], -dot(r, place.origin)].map(|v| v as f32));
    rows.iter().flatten().all(|v| v.is_finite()).then_some(rows)
}

fn volume(device: &Device, label: &str, [width, height, depth]: [u32; 3], usage: TextureUsages) -> TextureView {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d { width, height, depth_or_array_layers: depth },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D3,
        format: FORMAT,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    texture.create_view(&Default::default())
}
/// What pictures without air bind in its place. No shader of theirs reads it.
pub fn nothing(device: &Device) -> TextureView {
    volume(device, "no air", [1; 3], TextureUsages::TEXTURE_BINDING)
}

impl ScenePass {
    /// A part of the scene that the grid is filled from was replaced.
    pub(super) fn stale_air(&mut self) {
        if let Some(room) = &mut self.air {
            room.scene = None;
        }
    }
    /// Make the grid that this view needs now, or let go of it.
    pub(super) fn breathe(&mut self, gpu: &Gpu, view: &View) {
        let wanted = self.batch.environment.air.clone().zip(self.air_tools.clone());
        let quality = wanted.as_ref().map(|(air, _)| air.quality);
        if quality != self.air.as_ref().map(|room| room.quality) {
            self.air = wanted.as_ref().map(|(air, tools)| Room::new(gpu, tools, air.quality));
            self.relight();
        }
        let amount = if self.skips("air") { 0. } else { 1. };
        let lamps = self.world.lit().count();
        let lamp = self.spot.as_ref().or(self.lamps.atlas.as_ref()).unwrap_or(&self.shadow);
        let (Some(room), Some((air, tools))) = (&mut self.air, wanted) else { return };
        room.write(gpu, &air, view, self.batch.origin, lamps, amount);
        room.scene.get_or_insert_with(|| {
            let mut entries: Vec<_> = [(1, &self.lamps.lights), (14, &self.lamps.maps_table), (15, &self.lamps.cells)]
                .map(|(binding, buffer)| BindGroupEntry { binding, resource: buffer.as_entire_binding() })
                .into();
            let size = BufferSize::new(size_of::<super::Frame>() as u64);
            let frame = BufferBinding { buffer: &self.frames, offset: 0, size };
            entries.push(BindGroupEntry { binding: 0, resource: BindingResource::Buffer(frame) });
            entries.push(BindGroupEntry { binding: 6, resource: BindingResource::Sampler(&self.samplers[2]) });
            let compare = BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&self.compare) };
            let [sun_smoke, lamp_smoke] = self.smoke.or(&self.white);
            let shadows = [at(0, &self.shadow), compare, at(3, lamp), at(6, sun_smoke), at(7, lamp_smoke)];
            [(&tools.frame, &entries[..]), (&tools.shadows, &shadows)].map(|(layout, entries)| {
                gpu.device.create_bind_group(&BindGroupDescriptor { label: Some("air"), layout, entries })
            })
        });
    }
    pub(super) fn fill_air(&self, graph: &mut Graph) {
        let (Some(room), Some(tools)) = (&self.air, &self.air_tools) else { return };
        let Some([frame, shadows]) = &room.scene else { return };
        let [x, y, z] = room.cells;
        let mut pass = graph.compute("air");
        pass.set_bind_group(0, frame, &[]);
        if !room.empty {
            pass.set_pipeline(&tools.light);
            pass.set_bind_group(1, &room.own[0], &[]);
            pass.set_bind_group(2, shadows, &[]);
            pass.dispatch_workgroups(x.div_ceil(4), y.div_ceil(4), z.div_ceil(4));
        }
        pass.set_pipeline(&tools.gather);
        pass.set_bind_group(1, &room.own[1], &[]);
        pass.dispatch_workgroups((x + 1).div_ceil(8), (y + 1).div_ceil(8), 1);
    }
}
