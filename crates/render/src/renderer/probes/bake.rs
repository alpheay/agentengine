//! The part of [`probes`](super) that uses the card: draw what each probe sees, and find where the light goes.
use super::super::{
    Batch, Call, Frame, Gpu, Graph, Lamps, Result, ScenePass, World, at, depth,
    device::Resources,
    lamps::stride,
    materials::{DEPTH, Kind, Materials, SHADOW, depth_state},
    passes::{Recipe, exits},
    target,
    world::{Stream, View, assembly::Assemblies},
};
use super::{
    Bake, COLUMNS, LAMP, Light, NOWHERE, Names, ONE_SIDE, Plan, Probes, SIDE, SKY, SUN, Source, buffer, place_of,
    sky_of, solid,
};
use crate::{Cull, Environment, Scene, Shadow, pose::*, shaders::Pass};
use agentengine_core::jobs;
use agentengine_gpu::{Pipeline, Pipelines, wgpu::*};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;

/// Four numbers of 24 bits, see `surface_packed` in `include/exit.wgsl`.
const PACKED: TextureFormat = TextureFormat::Rgba32Float;
/// The way to the nearest and to the furthest thing that a probe can see, in metres. A probe would look through a wall
/// that is nearer.
const NEAR: f64 = 0.0001;
const FAR: f64 = 4000.;
/// So many faces are drawn before the card gets them, and so many sources are worked out at once.
const FACES: usize = 384;
pub const AT_ONCE: usize = 32;
/// Texels along a side of the map of a lamp for each face, for one that reaches further than `FAR_LAMP` metres, and of the
/// map of the sun. Four texels beside each other have to be open, and far away that is wider than a window.
const LAMP_SIDE: u32 = 128;
const FAR_LAMP_SIDE: u32 = 256;
const FAR_LAMP: f64 = 15.;
const SUN_SIDE: u32 = 2048;
/// So many times light is thrown back from a wall.
const TIMES: usize = 4;
/// Invocations of `probes.wgsl` that work together.
const GROUP: u32 = 64;
/// So many parts are sorted before the card gets them. It takes only 65535 groups at once, and Windows ends what takes
/// seconds.
const SORTED: usize = 1 << 19;
/// A probe that sees this much of the backs of things lies within something. One side of its cube is a sixth.
const WITHIN: f32 = 0.15;

/// `Job` in `probes.wgsl`.
#[derive(Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
struct Job {
    kind: u32,
    first: u32,
    row: u32,
    texels: f32,
    sky: [f32; 4],
    position: [f32; 3],
    inv_radius: f32,
    direction: [f32; 3],
    attenuation: f32,
    cone: f32,
    cone_attenuation: f32,
    depth: [f32; 2],
    to_map: [[f32; 4]; 4],
}

/// The pipelines, made when the first scene asks for probes.
pub struct Tools {
    layouts: [BindGroupLayout; 2],
    first: ComputePipeline,
    again: ComputePipeline,
    measure: ComputePipeline,
    sort: ComputePipeline,
    nearer: Sampler,
    linear: Sampler,
    nearest: Sampler,
    /// What draws the surfaces of each shader, by its layout, which no other one has, and what its pipelines depend on.
    made: HashMap<(BindGroupLayout, String), RenderPipeline>,
    silent: ShaderModule,
    /// A number for the text of `probes.wgsl`.
    pub text: u64,
}
impl Tools {
    pub fn new(gpu: &Gpu, shaders: &std::path::Path) -> Result<Self> {
        let device = &gpu.device;
        let file = shaders.join("probes.wgsl");
        let entry = |binding, ty| BindGroupLayoutEntry { binding, visibility: ShaderStages::COMPUTE, ty, count: None };
        let picture = |binding, sample_type, view_dimension| {
            entry(binding, BindingType::Texture { sample_type, view_dimension, multisampled: false })
        };
        let texture = |binding, sample_type| picture(binding, sample_type, TextureViewDimension::D2);
        let smooth = TextureSampleType::Float { filterable: true };
        let buffer = |binding, ty, has_dynamic_offset| {
            entry(binding, BindingType::Buffer { ty, has_dynamic_offset, min_binding_size: None })
        };
        let storage = |binding, read_only| buffer(binding, BufferBindingType::Storage { read_only }, false);
        let own = [
            buffer(0, BufferBindingType::Uniform, true),
            texture(1, TextureSampleType::Float { filterable: false }),
            texture(2, TextureSampleType::Depth),
            texture(3, TextureSampleType::Depth),
            entry(4, BindingType::Sampler(SamplerBindingType::Comparison)),
            entry(5, BindingType::Sampler(SamplerBindingType::Filtering)),
            storage(6, true),
            storage(7, false),
            entry(
                8,
                BindingType::StorageTexture {
                    access: StorageTextureAccess::WriteOnly,
                    format: TextureFormat::Rgba16Float,
                    view_dimension: TextureViewDimension::D3,
                },
            ),
            storage(9, false),
            entry(10, BindingType::Sampler(SamplerBindingType::Filtering)),
        ];
        let around = [
            buffer(8, BufferBindingType::Uniform, false),
            texture(9, smooth),
            picture(10, smooth, TextureViewDimension::D3),
            storage(11, true),
            picture(12, smooth, TextureViewDimension::D3),
        ];
        let layouts = [&own[..], &around].map(|entries| {
            device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("probes"), entries })
        });
        let whole = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("probes"),
            bind_group_layouts: &[Some(&layouts[0]), None, Some(&layouts[1])],
            immediate_size: 0,
        });
        let mut list = Pipelines::default();
        for name in ["first", "again", "measure", "sort"] {
            let whole = whole.clone();
            list.declare(name, &file, move |device, module, cache| {
                Pipeline::Compute(device.create_compute_pipeline(&ComputePipelineDescriptor {
                    label: Some("probes"),
                    layout: Some(&whole),
                    module,
                    entry_point: Some(name),
                    compilation_options: Default::default(),
                    cache,
                }))
            })?;
        }
        list.load(gpu)?;
        let find = |name| -> Result<_> {
            match list.get(name)? {
                Pipeline::Compute(pipeline) => Ok(pipeline.clone()),
                Pipeline::Render(_) => unreachable!(),
            }
        };
        let sampler = |filter, compare| {
            device.create_sampler(&SamplerDescriptor {
                mag_filter: filter,
                min_filter: filter,
                compare,
                ..Default::default()
            })
        };
        let silent = format!(
            "@fragment fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {{
                return vec4f(0.0, 0.0, 0.0, {:?} / (at.z * {:?} + {NEAR:?}));
            }}",
            NEAR * FAR,
            FAR - NEAR
        );
        let source = ShaderSource::Wgsl(silent.into());
        Ok(Self {
            first: find("first")?,
            again: find("again")?,
            measure: find("measure")?,
            sort: find("sort")?,
            nearer: sampler(FilterMode::Linear, Some(CompareFunction::Greater)),
            linear: sampler(FilterMode::Linear, None),
            nearest: sampler(FilterMode::Nearest, None),
            made: HashMap::new(),
            text: super::hash(agentengine_gpu::compose(&file)?.as_bytes()),
            silent: device.create_shader_module(ShaderModuleDescriptor { label: Some("silent"), source }),
            layouts,
        })
    }
    /// Make the pipelines that these materials need, on all cores.
    pub fn compile<'a>(
        &mut self,
        gpu: &Gpu,
        layouts: &super::super::Layouts,
        kinds: impl IntoIterator<Item = &'a Kind>,
    ) -> Result<()> {
        let mut missing: Vec<((BindGroupLayout, String), Recipe)> = Vec::new();
        // The others are not drawn here.
        for kind in kinds.into_iter().filter(|kind| kind.state.pass == Pass::Opaque) {
            let key = (kind.layout.clone(), kind.label.clone());
            if self.made.contains_key(&key) || missing.iter().any(|(known, _)| *known == key) {
                continue;
            }
            // One that needs the scene behind it, or does not tell what it is, only stops the light.
            let tells = exits(kind, true) && !kind.state.early && !kind.state.reads_scene;
            let mut constants = kind.constants.clone();
            let both = if kind.state.cull == Cull::None { 2 } else { 0 };
            if tells {
                constants.push(("SURFACE_PASS".to_owned(), f64::from(16 + both)));
            }
            let groups = [Some(&layouts.frame), Some(&kind.layout), Some(&layouts.light)];
            missing.push((
                key,
                Recipe {
                    layout: gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
                        label: Some("probes"),
                        bind_group_layouts: &groups,
                        immediate_size: 0,
                    }),
                    module: kind.module.clone(),
                    constants,
                    pixel: (!tells).then(|| (self.silent.clone(), "fs")),
                    // The back of a wall stops light too, and tells that a probe is within.
                    cull: None,
                    depth: depth_state(DEPTH, true, true),
                    target: PACKED.into(),
                },
            ));
        }
        let made = jobs::map(&missing, |(_, recipe)| {
            gpu.count_pipeline();
            recipe.build(gpu)
        });
        gpu.check()?;
        self.made.extend(missing.into_iter().map(|(key, _)| key).zip(made));
        Ok(())
    }
}

/// Where the solid scene and its light come from.
pub struct From<'a> {
    pub scene: &'a Scene,
    pub env: &'a Environment,
    pub wanted: &'a Probes,
    pub pass: &'a ScenePass,
}

/// All that stands still, ready to be drawn from anywhere, and what the probes have seen of it.
pub struct Set {
    materials: Materials,
    world: World,
    /// While one is here, no other mesh has its address, by which its triangles on the card are found.
    _meshes: Vec<crate::Mesh>,
    origin: V3,
    frames: Buffer,
    groups: Vec<BindGroup>,
    light: BindGroup,
    plan: Plan,
    homes: Vec<V3>,
    /// What all probes see, and the part of it that is drawn at once with its depth.
    seen: Texture,
    part: Texture,
    solid: TextureView,
}

/// One picture of the solid scene: how it is seen, and where it goes.
struct Face {
    view: View,
    frame: Frame,
    at: [u32; 2],
    side: u32,
}

/// The way that the faces of a cube look, and what is to the right in them, in the order of `probe_way`.
const FACE: [[V3; 2]; 6] = [
    [[1., 0., 0.], [0., 0., 1.]],
    [[-1., 0., 0.], [0., 0., -1.]],
    [[0., 1., 0.], [1., 0., 0.]],
    [[0., -1., 0.], [1., 0., 0.]],
    [[0., 0., 1.], [-1., 0., 0.]],
    [[0., 0., -1.], [1., 0., 0.]],
];
impl Face {
    /// One of six. `wide` is half its width at distance 1.
    fn of_cube(eye: V3, face: usize, wide: f64, [near, far]: [f64; 2], at: [u32; 2], side: u32) -> Self {
        let [ahead, right] = FACE[face];
        let back = scale(ahead, -1.);
        let pose = Pose { axes: [right, cross(back, right), back], origin: eye };
        let (a, b) = (near / (far - near), near * far / (far - near));
        let clip = [[1. / wide, 0., 0., 0.], [0., 1. / wide, 0., 0.], [0., 0., a, -1.], [0., 0., b, 0.]];
        let [width, height] = [wide; 2];
        let view = View { pose, near, far, width, height, shift: [0.; 2], parallel: false, shadow_anchor: [0.; 3] };
        Self { frame: Self::frame(&pose, &clip, side), view, at, side }
    }
    fn frame(pose: &Pose, clip: &M4, side: u32) -> Frame {
        Frame {
            view: to_f32(&pose.inverse().matrix()),
            inv_view: to_f32(&pose.matrix()),
            clip: to_f32(clip),
            camera: pose.origin.map(|v| v as f32),
            viewport: [side as f32; 2],
            pixel: [1. / side as f32; 2],
            ambient: [1.; 3],
            sun: [0., 1., 0.],
            fill: [0., 1., 0.],
            exposure: 1.,
            ..Default::default()
        }
    }
}

impl Set {
    pub fn new(
        gpu: &Gpu,
        tools: &mut Tools,
        &From { scene, env, pass, .. }: &From,
        names: &Names,
        plan: Plan,
        cache: &mut Resources,
    ) -> Result<Self> {
        let middle = plan.grids.first().map_or([0.; 3], |grid| grid.first);
        let view = crate::View {
            camera: Pose { origin: middle, ..Pose::default() },
            // The pipelines depend on it, and these are there already.
            environment: Environment { sky: None, ..env.clone() },
            layers: plan.layers,
            ..Default::default()
        };
        let mut assemblies = Assemblies::default();
        assemblies.sync(gpu, scene, view.layers, &mut 0)?;
        let mut batch = Batch::new(scene, &view, &Stream::default(), assemblies, None);
        batch.lamps.clear();
        batch.instances.retain(|one| {
            let is_empty = one.multimesh.as_ref().is_some_and(|items| items.is_empty());
            !one.assembly && one.pass == 0 && !is_empty && scene.get(one.id).is_some_and(super::still::counts)
        });
        batch.instances.sort_by_key(|one| names.nodes.get(&one.id));
        // The near one of two versions of a thing counts everywhere.
        for one in &mut batch.instances {
            (one.range, one.margins) = ([0., f64::INFINITY], [0.; 2]);
            if one.cast_shadow == Shadow::Only {
                one.cast_shadow = Shadow::On;
            }
        }
        let quality = pass.quality;
        let (textures, programs) = (&mut cache.textures, &mut cache.programs);
        let materials =
            Materials::new(gpu, &batch, &cache.shaders, &cache.layouts, &quality, programs, textures, None)?;
        let mut world = World::new(gpu, &batch, &materials, &mut cache.pages, None, &cache.layouts)?;
        gpu.queue.write_buffer(&world.table.clone(), 0, bytemuck::cast_slice(world.draws()));
        let mut graph = Graph::new(gpu, 0)?;
        world.motion(&mut graph);
        graph.submit(gpu)?;
        let step = stride(&gpu.device);
        let frames = gpu.device.create_buffer(&BufferDescriptor {
            label: Some("faces"),
            size: (step * FACES) as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lamps = Lamps::new(&gpu.device);
        let group = |i| {
            let layout = &cache.layouts.frame;
            ScenePass::group(&gpu.device, layout, &frames, i * step, &lamps, &pass.samplers, &world)
        };
        let groups = (0..FACES).map(group).collect();
        let make = |label, [width, height]: [u32; 2], format, usage| {
            let extent = Extent3d { width, height, depth_or_array_layers: 1 };
            agentengine_gpu::texture(&gpu.device, label, extent, format, 1, usage)
        };
        let part = [COLUMNS * 6 * SIDE, FACES as u32 / 6 / COLUMNS * SIDE];
        let drawn = TextureUsages::RENDER_ATTACHMENT;
        let set = Self {
            seen: make("probes see", plan.size(), PACKED, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST),
            part: make("some probes see", part, PACKED, drawn | TextureUsages::COPY_SRC),
            solid: make("depth of probes", part, DEPTH, drawn).create_view(&Default::default()),
            homes: plan.homes(&vec![0; plan.count]),
            light: pass.light_group.clone(),
            origin: batch.origin,
            _meshes: batch.meshes,
            materials,
            world,
            frames,
            groups,
            plan,
        };
        gpu.check()?;
        let used = set.world.items.iter().filter_map(|item| set.materials.kinds.get(item.look?.0));
        tools.compile(gpu, &cache.layouts, used)?;
        Ok(set)
    }
    fn write(&self, gpu: &Gpu, faces: &[Face]) {
        let step = stride(&gpu.device);
        let mut bytes = vec![0; step * faces.len()];
        for (to, face) in bytes.chunks_mut(step).zip(faces) {
            to[..size_of::<Frame>()].copy_from_slice(bytemuck::bytes_of(&face.frame));
        }
        gpu.queue.write_buffer(&self.frames, 0, &bytes);
    }

    /// Draw what these probes see, no more than `FACES` of them.
    pub fn look(&self, gpu: &Gpu, tools: &Tools, probes: &[usize]) -> Result<()> {
        // The outer texels of a face lie on its edges.
        let wide = f64::from(SIDE) / f64::from(SIDE - 1);
        let place = |i: usize| [i as u32 % COLUMNS * 6 * SIDE, i as u32 / COLUMNS * SIDE];
        let of_probe = |(slot, &i): (usize, &usize)| {
            let (eye, [x, y]) = (sub(self.homes[i], self.origin), place(slot));
            (0..6).map(move |face| Face::of_cube(eye, face, wide, [NEAR, FAR], [x + face as u32 * SIDE, y], SIDE))
        };
        let faces: Vec<Face> = probes.iter().enumerate().flat_map(of_probe).collect();
        self.write(gpu, &faces);
        // The simpler versions of a mesh are chosen for a finer picture, as somebody asks it where the walls are.
        let calls = jobs::map(&faces, |face| {
            self.world.plan(&self.materials, &face.view, &[vec![], vec![], vec![]], 16 * SIDE).opaque
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let part = self.part.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("probes see"),
                color_attachments: &[Some(target(&part, LoadOp::Clear(Color::TRANSPARENT)))],
                depth_stencil_attachment: Some(depth(&self.solid, LoadOp::Clear(0.), StoreOp::Discard)),
                ..Default::default()
            });
            pass.set_bind_group(2, &self.light, &[]);
            for ((face, group), calls) in faces.iter().zip(&self.groups).zip(&calls) {
                face.place(&mut pass);
                pass.set_bind_group(0, group, &[]);
                self.draw(&mut pass, calls, |call| {
                    let kind = self.materials.kinds.get(call.kind)?;
                    tools.made.get(&(kind.layout.clone(), kind.label.clone()))
                });
            }
        }
        for (slot, &i) in probes.iter().enumerate() {
            let at = |texture, [x, y]: [u32; 2]| TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: Origin3d { x, y, z: 0 },
                aspect: TextureAspect::All,
            };
            let size = Extent3d { width: 6 * SIDE, height: SIDE, depth_or_array_layers: 1 };
            encoder.copy_texture_to_texture(at(&self.part, place(slot)), at(&self.seen, place(i)), size);
        }
        gpu.submit(encoder).map(|_| ())
    }
    fn draw<'a>(&'a self, pass: &mut RenderPass, calls: &[Call], find: impl Fn(&Call) -> Option<&'a RenderPipeline>) {
        let mut kind = None;
        for call in calls {
            let key = (call.kind, call.shadow_cull);
            if kind != Some(key) {
                let Some(pipeline) = find(call) else { continue };
                pass.set_pipeline(pipeline);
                kind = Some(key);
            }
            if let Some(group) = self.materials.groups.get(call.group) {
                pass.set_bind_group(1, group, call.row.as_slice());
            }
            self.world.bind(pass, call.page);
            pass.draw_indexed(call.indices.clone(), call.base_vertex, call.instances.clone());
        }
    }

    /// Draw the depth of the solid scene as a lamp or a sun sees it. `start` is the first of `groups` for that.
    fn shade(&self, encoder: &mut CommandEncoder, map: &TextureView, faces: &[Face], start: usize) {
        let calls = jobs::map(faces, |face| {
            let planes = face.view.frustum(face.view.near, face.view.far).planes.to_vec();
            let [_, _, calls] =
                self.world.plan(&self.materials, &face.view, &[vec![], vec![], planes], face.side).shadow;
            calls
        });
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("light of probes"),
            depth_stencil_attachment: Some(depth(map, LoadOp::Clear(0.), StoreOp::Store)),
            ..Default::default()
        });
        for ((face, group), calls) in faces.iter().zip(&self.groups[start..]).zip(&calls) {
            face.place(&mut pass);
            pass.set_bind_group(0, group, &[]);
            self.draw(&mut pass, calls, |call| {
                let own = &self.materials;
                if !call.own {
                    return Some(&own.plain_shadow[call.shadow_cull]);
                }
                let two = own.two_sided[call.kind].as_ref().filter(|_| call.shadow_cull == 2);
                two.or(own.shadow[call.kind].as_ref())
            });
        }
    }

    /// How a sun sees the grids, and the way from the world to a place in its map.
    fn sun(&self, to: V3) -> (Face, [[f32; 4]; 4], f32) {
        // Beside them it is not known what hides the sun.
        const BESIDE: f64 = 2.;
        const BEFORE: f64 = 200.;
        let up = if to[1].abs() > 0.99 { [0., 0., 1.] } else { [0., 1., 0.] };
        let right = normalize(cross(up, to));
        let axes = [right, cross(to, right), to];
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for grid in &self.plan.grids {
            for corner in 0..8 {
                let side = |i: usize| if corner >> i & 1 == 1 { f64::from(grid.count[i]) - 0.5 } else { -0.5 };
                let point: V3 = std::array::from_fn(|i| grid.first[i] + side(i) * grid.cell[i]);
                for (i, axis) in axes.iter().enumerate() {
                    (low[i], high[i]) = (low[i].min(dot(*axis, point)), high[i].max(dot(*axis, point)));
                }
            }
        }
        let middle: V3 = std::array::from_fn(|i| (low[i] + high[i]) * 0.5);
        let [width, height] = [0, 1].map(|i| (high[i] - low[i]) * 0.5 + BESIDE);
        let eye = [middle[0], middle[1], high[2] + BEFORE];
        let eye = (0..3).fold([0.; 3], |sum, i| add(sum, scale(axes[i], eye[i])));
        let (near, far) = (0.1, high[2] - low[2] + BEFORE + BESIDE);
        let deep = 1. / (far - near);
        let clip = [[1. / width, 0., 0., 0.], [0., 1. / height, 0., 0.], [0., 0., deep, 0.], [0., 0., far * deep, 1.]];
        let place = [[0.5, 0., 0., 0.], [0., -0.5, 0., 0.], [0., 0., 1., 0.], [0.5, 0.5, 0., 1.]];
        let to_map = to_f32(&mul(&place, &mul(&clip, &Pose { axes, origin: eye }.inverse().matrix())));
        let pose = Pose { axes, origin: sub(eye, self.origin) };
        let view = View { pose, near, far, width, height, shift: [0.; 2], parallel: true, shadow_anchor: [0.; 3] };
        let face = Face { frame: Face::frame(&pose, &clip, SUN_SIDE), view, at: [0; 2], side: SUN_SIDE };
        (face, to_map, (2. * width.max(height) / f64::from(SUN_SIDE)) as f32)
    }
}
impl Face {
    fn place(&self, pass: &mut RenderPass) {
        let ([x, y], side) = (self.at, self.side);
        pass.set_viewport(x as f32, y as f32, side as f32, side as f32, 0., 1.);
        pass.set_scissor_rect(x, y, side, side);
    }
}

/// The buffers and groups for one run of `probes.wgsl`.
struct Run<'a> {
    gpu: &'a Gpu,
    tools: &'a Tools,
    set: &'a Set,
    jobs: Buffer,
    head: Buffer,
    homes: Buffer,
    sums: Buffer,
    found: Buffer,
    lights: [TextureView; 2],
    lamps: TextureView,
    suns: Vec<TextureView>,
}
/// How much a run needs.
#[derive(Default)]
struct Room {
    /// Vectors in `sums`.
    sums: usize,
    /// Numbers of 16 bits in `found`.
    found: usize,
    /// Texels of the maps of all lamps.
    lamps: [u32; 2],
    suns: u32,
}
impl<'a> Run<'a> {
    fn new(gpu: &'a Gpu, tools: &'a Tools, set: &'a Set, places: &[u32], room: Room) -> Self {
        let device = &gpu.device;
        let make = |label, bytes: usize, usage| {
            device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size: bytes.max(64) as u64,
                usage: usage | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let map = |label, width, height| {
            let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
            let extent = Extent3d { width, height, depth_or_array_layers: 1 };
            let texture = agentengine_gpu::texture(device, label, extent, SHADOW, 1, usage);
            texture.create_view(&Default::default())
        };
        let storage = BufferUsages::STORAGE;
        let sun = SUN_SIDE.pow(room.suns.min(1));
        let run = Self {
            jobs: make("jobs of probes", JOB * AT_ONCE, BufferUsages::UNIFORM),
            head: buffer(gpu, bytemuck::bytes_of(&set.plan.head(Light::default())), BufferUsages::UNIFORM),
            homes: make("homes of probes", 32 * places.len(), storage),
            sums: make("sums of probes", 16 * room.sums, storage),
            found: make("found by probes", 2 * room.found, storage),
            lights: [0; 2].map(|_| {
                let format = TextureFormat::Rgba16Float;
                solid(gpu, "light of probes", set.plan.lights(), format, TextureUsages::STORAGE_BINDING)
            }),
            lamps: map("lamps of probes", room.lamps[0].max(1), room.lamps[1].max(1)),
            suns: (0..room.suns.max(1)).map(|_| map("sun of probes", sun, sun)).collect(),
            gpu,
            tools,
            set,
        };
        let mut homes: Vec<[u32; 4]> = Vec::with_capacity(2 * places.len());
        for ((home, place), spot) in set.homes.iter().zip(places).zip(set.plan.spots()) {
            let [x, y, z] = home.map(|v| (v as f32).to_bits());
            homes.extend([[x, y, z, *place], spot]);
        }
        gpu.queue.write_buffer(&run.homes, 0, bytemuck::cast_slice(&homes));
        run
    }
    fn write(&self, jobs: &[Job]) {
        let mut bytes = vec![0; JOB * jobs.len()];
        for (to, job) in bytes.chunks_mut(JOB).zip(jobs) {
            to[..size_of::<Job>()].copy_from_slice(bytemuck::bytes_of(job));
        }
        self.gpu.queue.write_buffer(&self.jobs, 0, &bytes);
    }
    /// Group 0, which writes this light, and group 2, which reads the other one.
    fn groups(&self, next: usize, sun: usize, homes: &Buffer, [depths, parts]: [&TextureView; 2]) -> [BindGroup; 2] {
        let device = &self.gpu.device;
        let seen = self.set.seen.create_view(&Default::default());
        let entries = [
            BindGroupEntry {
                binding: 0,
                resource: BindingResource::Buffer(BufferBinding {
                    buffer: &self.jobs,
                    offset: 0,
                    size: BufferSize::new(size_of::<Job>() as u64),
                }),
            },
            at(1, &seen),
            at(2, &self.lamps),
            at(3, &self.suns[sun]),
            BindGroupEntry { binding: 4, resource: BindingResource::Sampler(&self.tools.nearer) },
            BindGroupEntry { binding: 5, resource: BindingResource::Sampler(&self.tools.linear) },
            BindGroupEntry { binding: 6, resource: self.homes.as_entire_binding() },
            BindGroupEntry { binding: 7, resource: self.sums.as_entire_binding() },
            at(8, &self.lights[next]),
            BindGroupEntry { binding: 9, resource: self.found.as_entire_binding() },
            BindGroupEntry { binding: 10, resource: BindingResource::Sampler(&self.tools.nearest) },
        ];
        let make = |i: usize, entries: &[BindGroupEntry]| {
            let layout = &self.tools.layouts[i];
            device.create_bind_group(&BindGroupDescriptor { label: Some("probes"), layout, entries })
        };
        let head = BindGroupEntry { binding: 8, resource: self.head.as_entire_binding() };
        let homes = BindGroupEntry { binding: 11, resource: homes.as_entire_binding() };
        [make(0, &entries), make(1, &[head, at(9, depths), at(10, &self.lights[1 - next]), homes, at(12, parts)])]
    }
    fn read(&self, mut encoder: CommandEncoder, from: &Buffer) -> Result<Vec<u8>> {
        let buffer = self.gpu.device.create_buffer(&BufferDescriptor {
            label: Some("read probes"),
            size: from.size(),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(from, 0, &buffer, 0, from.size());
        Ok(self.gpu.map_read(&buffer, self.gpu.submit(encoder)?)?.to_vec())
    }
    fn read_found(&self, encoder: CommandEncoder, count: usize) -> Result<Vec<u16>> {
        let bytes = self.read(encoder, &self.found)?;
        Ok(bytes.as_chunks::<2>().0.iter().take(count).map(|b| u16::from_le_bytes(*b)).collect())
    }
}
/// Bytes from one job to the next.
const JOB: usize = 256;

impl Set {
    /// How far each probe sees. And for each the way to the nearest back of something with how much it sees of those, or
    /// the way to what it touches with -1.
    fn measure(&self, gpu: &Gpu, tools: &Tools) -> Result<(Vec<u16>, Vec<[f32; 4]>)> {
        let count = self.plan.count;
        let [width, height] = self.plan.size();
        let room = Room { sums: count, found: (width * height) as usize, ..Room::default() };
        let run = Run::new(gpu, tools, self, &vec![0; count], room);
        let none = [&depths_on_card(gpu, [COLUMNS * 6 * SIDE, SIDE], None), &Plan::default().parts_on_card(gpu, &[])];
        let [own, around] = run.groups(0, 0, &self.plan.homes_on_card(gpu, &vec![0; count]), none);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&tools.measure);
            pass.set_bind_group(0, &own, &[0]);
            pass.set_bind_group(2, &around, &[]);
            pass.dispatch_workgroups(count as u32, 1, 1);
        }
        let depths = run.read_found(encoder, (width * height) as usize)?;
        let backs = run.read(gpu.device.create_command_encoder(&Default::default()), &run.sums)?;
        Ok((depths, bytemuck::pod_collect_to_vec::<u8, [f32; 4]>(&backs)[..count].to_vec()))
    }
    /// Who sees the parts of the cells.
    fn sort(&self, gpu: &Gpu, tools: &Tools, places: &[u32], depths: &[u16]) -> Result<Vec<u32>> {
        let run = Run::new(gpu, tools, self, places, Room { found: 2 * self.plan.parts, ..Room::default() });
        let depths = depths_on_card(gpu, self.plan.size(), Some(depths));
        let none = Plan::default().parts_on_card(gpu, &[]);
        let [own, around] = run.groups(0, 0, &self.plan.homes_on_card(gpu, places), [&depths, &none]);
        let jobs = self.plan.grids.iter().enumerate().flat_map(|(first, grid)| {
            (0..grid.parts()).step_by(SORTED).map(move |start| {
                let job = Job { kind: start as u32, first: first as u32, row: grid.part as u32, ..Job::default() };
                (job, (grid.parts() - start).min(SORTED) as u32)
            })
        });
        for jobs in jobs.collect::<Vec<_>>().chunks(AT_ONCE) {
            run.write(&jobs.iter().map(|(job, _)| *job).collect::<Vec<_>>());
            for (i, (_, parts)) in jobs.iter().enumerate() {
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                {
                    let mut pass = encoder.begin_compute_pass(&Default::default());
                    pass.set_pipeline(&tools.sort);
                    pass.set_bind_group(0, &own, &[(i * JOB) as u32]);
                    pass.set_bind_group(2, &around, &[]);
                    pass.dispatch_workgroups(parts.div_ceil(GROUP), 1, 1);
                }
                gpu.submit(encoder)?;
            }
        }
        let words = run.read(gpu.device.create_command_encoder(&Default::default()), &run.found)?;
        Ok(words.as_chunks::<4>().0.iter().take(self.plan.parts).map(|b| u32::from_le_bytes(*b)).collect())
    }

    /// Where the light of these sources goes, no more than `AT_ONCE` of them.
    pub fn light(&self, gpu: &Gpu, tools: &Tools, bake: &Bake, sources: &[Source]) -> Result<Vec<Vec<Light>>> {
        let count = self.plan.count;
        let (mut jobs, mut faces, mut suns) = (Vec::new(), Vec::new(), Vec::new());
        // How large the picture with the maps of all lamps is.
        let mut lamps = [0; 2];
        for (i, source) in sources.iter().enumerate() {
            let mut job = Job { kind: source[0], first: (3 * i * count) as u32, ..Job::default() };
            let number = |i: usize| f32::from_bits(source[i + 1]);
            match source[0] {
                SKY | ONE_SIDE => job.sky = sky_of(source),
                SUN => {
                    let (face, to_map, texel) = self.sun([0, 1, 2].map(|i| f64::from(number(i))));
                    job.direction = [number(0), number(1), number(2)];
                    (job.to_map, job.texels) = (to_map, texel);
                    job.row = suns.len() as u32;
                    suns.push(face);
                }
                LAMP => {
                    job.position = [number(0), number(1), number(2)];
                    job.inv_radius = number(3);
                    job.direction = [number(4), number(5), number(6)];
                    job.attenuation = number(7);
                    (job.cone, job.cone_attenuation) = (number(8), number(9));
                    let far = 1. / f64::from(job.inv_radius);
                    // With a fixed one 16 bits would be too few to tell far walls apart.
                    let near = f64::from(number(10));
                    let side = if far > FAR_LAMP { FAR_LAMP_SIDE } else { LAMP_SIDE };
                    let k = near / (far - near);
                    job.depth = [-k as f32, (k * far) as f32];
                    (job.row, job.texels) = (lamps[1], side as f32);
                    let eye = sub(job.position.map(f64::from), self.origin);
                    faces.extend((0..6).map(|face| {
                        let at = [face as u32 * side, job.row];
                        Face::of_cube(eye, face, 1., [near, far], at, side)
                    }));
                    lamps = [lamps[0].max(6 * side), lamps[1] + side];
                }
                _ => {}
            }
            jobs.push(job);
        }
        let room = Room { sums: 3 * count * sources.len(), lamps, suns: suns.len() as u32, found: 0 };
        let run = Run::new(gpu, tools, self, &bake.places, room);
        run.write(&jobs);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let start = faces.len();
        faces.append(&mut suns);
        self.write(gpu, &faces);
        self.shade(&mut encoder, &run.lamps, &faces[..start], 0);
        for (i, sun) in faces[start..].iter().enumerate() {
            self.shade(&mut encoder, &run.suns[i], std::slice::from_ref(sun), start + i);
        }
        {
            let groups: Vec<_> = (0..run.suns.len())
                .map(|sun| [0, 1].map(|next| run.groups(next, sun, &bake.homes, [&bake.view, &bake.known])))
                .collect();
            let mut pass = encoder.begin_compute_pass(&Default::default());
            for (i, job) in jobs.iter().enumerate() {
                let sun = if job.kind == SUN { job.row as usize } else { 0 };
                for time in 0..TIMES {
                    let [own, around] = &groups[sun][time % 2];
                    pass.set_pipeline(if time == 0 { &tools.first } else { &tools.again });
                    pass.set_bind_group(0, own, &[(i * JOB) as u32]);
                    pass.set_bind_group(2, around, &[]);
                    pass.dispatch_workgroups(count as u32, 1, 1);
                }
            }
        }
        let bytes = run.read(encoder, &run.sums)?;
        let all: Vec<[f32; 4]> = bytemuck::pod_collect_to_vec(&bytes);
        Ok(all.as_chunks::<3>().0.chunks(count).map(<[Light]>::to_vec).collect())
    }
}

/// The picture of how far all probes see.
pub fn depths_on_card(gpu: &Gpu, [width, height]: [u32; 2], depths: Option<&[u16]>) -> TextureView {
    let extent = Extent3d { width, height, depth_or_array_layers: 1 };
    let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    let texture = agentengine_gpu::texture(&gpu.device, "depths of probes", extent, TextureFormat::R16Float, 1, usage);
    if let Some(depths) = depths {
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(2 * width), rows_per_image: None };
        gpu.queue.write_texture(texture.as_image_copy(), bytemuck::cast_slice(depths), layout, extent);
    }
    texture.create_view(&Default::default())
}

/// Where the probes are, how far they see, and who sees the parts of the cells.
type Seen = (Vec<u32>, Vec<u16>, Vec<u32>);

/// A bake that is not finished. It goes on in steps, so that a window can show pictures between them.
pub struct Going {
    pub key: String,
    set: Set,
    places: Vec<u32>,
    /// Probes that are still to be drawn.
    left: Vec<usize>,
    /// Those that were within something and have moved.
    has_moved: bool,
    began: std::time::Instant,
}
impl Going {
    pub fn new(key: String, set: Set, began: std::time::Instant) -> Self {
        let count = set.plan.count;
        Self { key, set, places: vec![0; count], left: (0..count).rev().collect(), has_moved: false, began }
    }
    /// The next step. It gives the bake with the last one, still without light.
    pub fn step(&mut self, gpu: &Gpu, tools: &Tools) -> Result<Option<Seen>> {
        if !self.left.is_empty() {
            let from = self.left.len().saturating_sub(FACES / 6);
            let now: Vec<usize> = self.left.drain(from..).rev().collect();
            self.set.look(gpu, tools, &now)?;
            return Ok(None);
        }
        let (depths, found) = self.set.measure(gpu, tools)?;
        let within = |found: &[f32; 4]| found[3] > WITHIN || found[3] < 0.;
        if self.has_moved {
            for (place, found) in self.places.iter_mut().zip(&found) {
                if within(found) {
                    *place = NOWHERE;
                }
            }
            let parts = self.set.sort(gpu, tools, &self.places, &depths)?;
            return Ok(Some((std::mem::take(&mut self.places), depths, parts)));
        }
        self.has_moved = true;
        let cells: Vec<V3> = self.set.plan.probes().map(|(grid, _)| grid.cell).collect();
        for (i, found) in found.iter().enumerate().filter(|(_, found)| within(found)) {
            // Out through the nearest wall, if that is not too far, or away from what it touches.
            const BEYOND: f64 = 0.15;
            const AWAY: f64 = 0.05;
            let way: V3 = std::array::from_fn(|axis| f64::from(found[axis]));
            let far = length(way).max(1e-6);
            let out = scale(way, if found[3] < 0. { -AWAY / far } else { 1. + BEYOND / far });
            let shift: V3 = std::array::from_fn(|axis| out[axis] * 2. / cells[i][axis]);
            if shift.iter().all(|v| v.abs() < 0.95) {
                self.places[i] = place_of(shift);
                self.left.push(i);
            }
        }
        self.left.reverse();
        self.set.homes = self.set.plan.homes(&self.places);
        Ok(None)
    }
    /// What it was made with, and how many seconds ago it began.
    pub fn done(self) -> (String, Set, f64) {
        (self.key, self.set, self.began.elapsed().as_secs_f64())
    }
}
impl Set {
    pub fn plan(&self) -> &Plan {
        &self.plan
    }
    /// For light that a bake from a file does not have: what its probes see.
    pub fn look_again(&mut self, gpu: &Gpu, tools: &Tools, places: &[u32]) -> Result<()> {
        self.homes = self.plan.homes(places);
        let all: Vec<usize> = (0..places.len()).filter(|i| places[*i] != NOWHERE).collect();
        all.chunks(FACES / 6).try_for_each(|some| self.look(gpu, tools, some))
    }
}
