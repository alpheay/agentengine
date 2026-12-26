//! Steps of the simulation on the graphics card.
use crate::layout::{BLOCK, Job, PARTICLE, Seen, Step, shader};
use crate::store::{Store, buffer, enlarge};
use agentengine_core::{Fault, Result};
use agentengine_gpu::{Frame, Gpu, Graph, wgpu::*};
use bytemuck::Zeroable;
use std::ops::Range;

pub(crate) fn entry(binding: u32, visibility: ShaderStages, ty: BindingType) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry { binding, visibility, ty, count: None }
}
pub(crate) fn storage(read_only: bool) -> BindingType {
    BindingType::Buffer {
        ty: BufferBindingType::Storage { read_only },
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}
pub(crate) fn uniform<T>(dynamic: bool) -> BindingType {
    BindingType::Buffer {
        ty: BufferBindingType::Uniform,
        has_dynamic_offset: dynamic,
        min_binding_size: BufferSize::new(size_of::<T>() as u64),
    }
}
pub(crate) fn part<T>(buffer: &Buffer) -> BindingResource<'_> {
    BindingResource::Buffer(BufferBinding { buffer, offset: 0, size: BufferSize::new(size_of::<T>() as u64) })
}
const FIX: &str = "Correct the shader in crates/particles/shaders";
/// The shader that these files make together.
pub(crate) fn read(label: &str, names: &[&'static str]) -> Result<naga::Module> {
    let text = shader(names);
    naga::front::wgsl::parse_str(&text).map_err(|e| Fault::new(e.emit_to_string(&text)).at(label, 0).fix(FIX))
}
pub(crate) fn module(gpu: &Gpu, label: &str, names: &[&'static str]) -> Result<ShaderModule> {
    compile(gpu, label, read(label, names)?)
}
/// Compile a shader, and report what is wrong with it instead of a panic later.
pub(crate) fn compile(gpu: &Gpu, label: &str, read: naga::Module) -> Result<ShaderModule> {
    let scope = gpu.device.push_error_scope(ErrorFilter::Validation);
    let module = gpu.module(label, read);
    let Some(error) = pollster::block_on(scope.pop()) else { return Ok(module) };
    let messages = pollster::block_on(module.get_compilation_info()).messages;
    let cause = messages.into_iter().next().map_or_else(|| error.to_string(), |message| message.message);
    Err(Fault::new(cause).at(label, 0).fix(FIX))
}
pub(crate) fn compute(gpu: &Gpu, module: &ShaderModule, layout: &BindGroupLayout, name: &str) -> ComputePipeline {
    gpu.count_pipeline();
    let layout = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some(name),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    gpu.device.create_compute_pipeline(&ComputePipelineDescriptor {
        label: Some(name),
        layout: Some(&layout),
        module,
        entry_point: Some(name),
        compilation_options: Default::default(),
        cache: None,
    })
}

/// The stride of a uniform with an offset.
pub(crate) const STRIDE: u64 = 256;
/// Workgroups of one dispatch.
pub(crate) const GROUPS: u32 = 65535;
/// More steps or particles than this go into another submission, so that the card can do other work in between.
const ROUNDS: i64 = 256;
const AT_ONCE: u64 = 48 << 20;
const STEP_BYTES: u64 = 16 << 20;

/// The emitters of one entity that have to catch up.
pub(crate) struct Behind {
    /// The tick that they have reached.
    pub from: i64,
    /// Kind, blocks and generation of each.
    pub streams: Vec<(u32, u32, usize)>,
}

pub(crate) struct Simulation {
    pipeline: ComputePipeline,
    layout: BindGroupLayout,
    group: Option<(u64, BindGroup)>,
    steps: Buffer,
    blocks: Buffer,
    rounds: Buffer,
    seen: Buffer,
    /// The depth of the last picture, and where that had its zero in the world.
    depth: TextureView,
    pub seen_from: Option<[f64; 3]>,
    listed: Vec<[u32; 2]>,
    revision: u64,
    graph: Graph,
    timed: bool,
    pub frames: Vec<Frame>,
}

impl Simulation {
    pub fn new(gpu: &Gpu) -> Result<Self> {
        let at = ShaderStages::COMPUTE;
        let mut entries = vec![entry(0, at, storage(false)), entry(1, at, storage(false))];
        entries.extend((2..7).map(|i| entry(i, at, storage(true))));
        entries.push(entry(7, at, uniform::<Job>(true)));
        entries.push(entry(8, at, uniform::<Seen>(false)));
        entries.push(entry(
            9,
            at,
            BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: false },
                view_dimension: TextureViewDimension::D2,
                multisampled: false,
            },
        ));
        let layout = gpu
            .device
            .create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("particle step"), entries: &entries });
        let module = module(gpu, "step.wgsl", &["step.wgsl"])?;
        let pipeline = compute(gpu, &module, &layout, "step");
        let nothing = agentengine_gpu::texture(
            &gpu.device,
            "no depth",
            Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            TextureFormat::R32Float,
            1,
            TextureUsages::TEXTURE_BINDING,
        );
        let usage = BufferUsages::STORAGE;
        let seen = buffer(gpu, "seen by particles", size_of::<Seen>() as u64, BufferUsages::UNIFORM)?;
        Ok(Self {
            pipeline,
            layout,
            group: None,
            steps: buffer(gpu, "particle steps", 4096, usage)?,
            blocks: buffer(gpu, "particle blocks", 4096, usage)?,
            rounds: buffer(gpu, "particle rounds", 4096, BufferUsages::UNIFORM)?,
            seen,
            depth: nothing.create_view(&Default::default()),
            seen_from: None,
            listed: Vec::new(),
            revision: 0,
            graph: Graph::new(gpu, 0)?,
            timed: false,
            frames: Vec::new(),
        })
    }
    /// Measure how long the steps take from now on.
    pub fn time(&mut self, gpu: &Gpu, on: bool) -> Result<()> {
        (self.timed, self.graph) = (on, Graph::new(gpu, if on { 4 } else { 0 })?);
        self.frames.clear();
        Ok(())
    }
    /// What the last picture saw, for particles that bounce off it.
    pub fn see(&mut self, gpu: &Gpu, depth: &TextureView, seen: &Seen, origin: [f64; 3]) {
        self.seen_from = Some(origin);
        if self.depth != *depth {
            self.depth = depth.clone();
            self.revision += 1;
        }
        gpu.queue.write_buffer(&self.seen, 0, bytemuck::bytes_of(seen));
    }

    /// Bring all emitters to `now`. `fill` writes the step of one entity at a tick into the list, by kind. `leave` is
    /// that of [`Store::flush`].
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        gpu: &Gpu,
        store: &mut Store,
        behind: &[Behind],
        clear: &[Range<u32>],
        now: i64,
        leave: bool,
        mut fill: impl FnMut(usize, i64, &mut [Step]),
    ) -> Result<()> {
        self.frames.clear();
        self.graph.begin(gpu);
        store.flush(gpu, &mut self.graph.encoder, leave)?;
        for range in clear {
            let bytes = u64::from(range.end - range.start) * PARTICLE;
            self.graph.encoder.clear_buffer(&store.particles, u64::from(range.start) * PARTICLE, Some(bytes));
        }
        // Those that are far behind come first in the list of each generation, so that a step needs only its beginning.
        let levels = behind.iter().flat_map(|b| &b.streams).map(|s| s.2 + 1).max().unwrap_or(0);
        let mut listed = Vec::new();
        let mut parts: Vec<Vec<(i64, u32, u32)>> = Vec::new();
        for level in 0..levels {
            let mut own: Vec<_> = behind
                .iter()
                .flat_map(|b| b.streams.iter().filter(|s| s.2 == level).map(|s| (b.from, s.0, s.1)))
                .collect();
            own.sort_by_key(|s| s.0);
            let mut ends = Vec::new();
            let first = listed.len() as u32;
            for (from, kind, blocks) in own {
                listed.extend((0..blocks).map(|block| [kind, block]));
                ends.push((from, first, listed.len() as u32));
            }
            parts.push(ends);
        }
        if listed.is_empty() {
            return if clear.is_empty() && !leave { Ok(()) } else { self.submit(gpu) };
        }
        let mut new = enlarge(gpu, &mut self.blocks, "particle blocks", listed.len() as u64 * 8)?;
        if listed != self.listed || new {
            gpu.queue.write_buffer(&self.blocks, 0, bytemuck::cast_slice(&listed));
            self.listed = listed;
        }
        let kinds = store.list.len();
        let row = (kinds * size_of::<Step>()) as u64;
        let work = self.listed.len() as u64 * u64::from(BLOCK);
        let most = ROUNDS.min((STEP_BYTES / row).max(1) as i64).min((AT_ONCE / work).max(1) as i64);
        let mut tick = behind.iter().map(|b| b.from).min().unwrap_or(now);
        while tick < now {
            let count = (now - tick).min(most);
            let mut steps = vec![Step::zeroed(); kinds * count as usize];
            let mut jobs: Vec<(Job, u32)> = Vec::new();
            for (round, steps) in steps.chunks_exact_mut(kinds).enumerate() {
                let tick = tick + round as i64;
                for (i, one) in behind.iter().enumerate().filter(|(_, b)| b.from <= tick) {
                    debug_assert!(!one.streams.is_empty());
                    fill(i, tick, steps);
                }
                for ends in &parts {
                    let Some(last) = ends.iter().rfind(|(from, ..)| *from <= tick) else { continue };
                    let mut first = last.1;
                    while first < last.2 {
                        let groups = (last.2 - first).min(GROUPS);
                        // The shader calls them `block` and `step`.
                        let job = Job { first, count: (round * kinds) as u32, ..Job::default() };
                        jobs.push((job, groups));
                        first += groups;
                    }
                }
            }
            new |= enlarge(gpu, &mut self.steps, "particle steps", steps.len() as u64 * size_of::<Step>() as u64)?;
            new |= enlarge(gpu, &mut self.rounds, "particle rounds", jobs.len() as u64 * STRIDE)?;
            gpu.queue.write_buffer(&self.steps, 0, bytemuck::cast_slice(&steps));
            gpu.queue.write_buffer(&self.rounds, 0, &strided(jobs.iter().map(|j| j.0)));
            self.revision += u64::from(std::mem::take(&mut new));
            let group = self.bind(gpu, store);
            {
                let mut pass = self.graph.compute("particle steps");
                pass.set_pipeline(&self.pipeline);
                for (i, (_, groups)) in jobs.iter().enumerate() {
                    pass.set_bind_group(0, &group, &[i as u32 * STRIDE as u32]);
                    pass.dispatch_workgroups(*groups, 1, 1);
                }
            }
            self.submit(gpu)?;
            tick += count;
        }
        Ok(())
    }
    fn submit(&mut self, gpu: &Gpu) -> Result<()> {
        let frame = self.graph.submit(gpu)?;
        if self.timed {
            self.frames.push(frame);
        }
        Ok(())
    }
    fn bind(&mut self, gpu: &Gpu, store: &Store) -> BindGroup {
        let key = self.revision << 32 | store.revision;
        if let Some((old, group)) = &self.group
            && *old == key
        {
            return group.clone();
        }
        let buffers =
            [&store.particles, &store.points, &self.steps, &store.kinds, &self.blocks, &store.tables, &store.surfaces];
        let mut entries: Vec<_> = buffers
            .iter()
            .enumerate()
            .map(|(i, b)| BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() })
            .collect();
        entries.push(BindGroupEntry { binding: 7, resource: part::<Job>(&self.rounds) });
        entries.push(BindGroupEntry { binding: 8, resource: part::<Seen>(&self.seen) });
        entries.push(BindGroupEntry { binding: 9, resource: BindingResource::TextureView(&self.depth) });
        let group = gpu.device.create_bind_group(&BindGroupDescriptor {
            label: Some("particle step"),
            layout: &self.layout,
            entries: &entries,
        });
        self.group = Some((key, group.clone()));
        group
    }
}

/// Uniforms with room between them.
pub(crate) fn strided(jobs: impl Iterator<Item = Job>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for job in jobs {
        bytes.extend_from_slice(bytemuck::bytes_of(&job));
        bytes.resize(bytes.len().next_multiple_of(STRIDE as usize), 0);
    }
    bytes
}
