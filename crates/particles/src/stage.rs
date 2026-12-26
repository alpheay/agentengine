//! What one picture needs: which particles it shows, in which order, and with which numbers they are drawn.
use crate::draw::Holds;
use crate::layout::{BLOCK, Eye, Job, Kind, Show};
use crate::simulate::{GROUPS, STRIDE, compute, entry, module, part, storage, strided, uniform};
use crate::store::{Store, buffer, enlarge};
use agentengine_core::Result;
use agentengine_gpu::{Gpu, Graph, wgpu::*};
use std::collections::BTreeMap;
use std::sync::Weak;

/// Places that one workgroup sorts.
const SORTED: u32 = 256;
/// Numbers that each of those counts, one for each value of a digit.
const DIGITS: u32 = 64;

/// One draw call: the bodies or the tails of one emitter.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub show: Show,
    pub table: u32,
    pub blocks: u32,
    pub sorted: bool,
    pub shape: Shape,
    pub soft: bool,
    pub solid: bool,
    pub texture: usize,
    /// A ribbon repeats its texture along its length.
    pub repeat: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Shape {
    Quad,
    Trail,
    Mesh,
}

/// The shadow of an item before one of the lights of the picture.
#[derive(Clone, Debug)]
pub(crate) struct Cast {
    /// Its place is that in the view of the light.
    pub item: Item,
    pub light: usize,
    /// How many places the emitter has. The shader leaves out the empty ones.
    pub capacity: u32,
}

/// The compute pipelines, and the layout of the bind group for drawing.
pub(crate) struct Stages {
    mark: ComputePipeline,
    gather: ComputePipeline,
    spread: ComputePipeline,
    pack: ComputePipeline,
    command: ComputePipeline,
    tally: ComputePipeline,
    move_items: ComputePipeline,
    layout: BindGroupLayout,
    pub draw_layout: BindGroupLayout,
    samplers: [Sampler; 2],
    free: Vec<Stage>,
}

/// The last picture of a kind, and which pipelines draw it: the name of its target and its samples.
pub(crate) struct Drawn {
    pub stage: Stage,
    pub target: (String, u32),
    pub holds: Holds,
}

/// The buffers of one picture. Another picture of the same submission has its own.
pub(crate) struct Stage {
    busy: Weak<()>,
    pub eye: Buffer,
    pub shows: Buffer,
    pub blocks: Buffer,
    sums: Buffer,
    order: [Buffer; 2],
    commands: Buffer,
    jobs: Buffer,
    revision: u64,
    orders: Option<(u64, [BindGroup; 2])>,
    groups: (u64, BTreeMap<(usize, bool), BindGroup>),
    pub items: Vec<Item>,
    /// Their numbers for the shader lie behind those of the items.
    pub casts: Vec<Cast>,
}

impl Stages {
    pub fn new(gpu: &Gpu) -> Result<Self> {
        let at = ShaderStages::COMPUTE;
        let mut entries: Vec<_> = (0..4).map(|i| entry(i, at, storage(true))).collect();
        entries.extend((4..8).map(|i| entry(i, at, storage(false))));
        entries.push(entry(8, at, uniform::<Eye>(false)));
        entries.push(entry(9, at, uniform::<Job>(true)));
        let group = |label, entries: &[_]| {
            gpu.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let layout = group("particle order", &entries);
        let (see, both) = (ShaderStages::VERTEX, ShaderStages::VERTEX_FRAGMENT);
        let picture = BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable: true },
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let draw_layout = group(
            "particles",
            &[
                entry(0, see, storage(true)),
                entry(1, see, storage(true)),
                entry(2, see, storage(true)),
                entry(3, both, uniform::<Eye>(false)),
                entry(4, both, uniform::<Show>(true)),
                entry(5, both, uniform::<Kind>(true)),
                entry(
                    6,
                    see,
                    BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: BufferSize::new(TABLE),
                    },
                ),
                entry(7, ShaderStages::FRAGMENT, picture),
                entry(8, ShaderStages::FRAGMENT, BindingType::Sampler(SamplerBindingType::Filtering)),
            ],
        );
        let module = module(gpu, "order.wgsl", &["order.wgsl"])?;
        let make = |name| compute(gpu, &module, &layout, name);
        let sampler = |along| {
            gpu.device.create_sampler(&SamplerDescriptor {
                label: Some("particles"),
                address_mode_v: along,
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                mipmap_filter: MipmapFilterMode::Linear,
                ..Default::default()
            })
        };
        Ok(Self {
            mark: make("mark"),
            gather: make("gather"),
            spread: make("spread"),
            pack: make("pack"),
            command: make("command"),
            tally: make("tally"),
            move_items: make("move_items"),
            samplers: [sampler(AddressMode::ClampToEdge), sampler(AddressMode::Repeat)],
            layout,
            draw_layout,
            free: Vec::new(),
        })
    }

    /// Whether a picture that nobody has submitted yet shows particles.
    pub fn waits(&self, last: [&Option<Drawn>; 2]) -> bool {
        let last = last.into_iter().flatten().map(|drawn| &drawn.stage);
        self.free.iter().chain(last).any(|stage| stage.busy.strong_count() > 0 && !stage.is_empty())
    }
    /// Decide what this picture shows, and record the work for it.
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        graph: &mut Graph,
        store: &Store,
        textures: &[TextureView],
        eye: &Eye,
        mut items: Vec<Item>,
        casts: Vec<Cast>,
        old: Option<Stage>,
    ) -> Result<Stage> {
        self.free.extend(old);
        let free = self.free.iter().position(|s| s.busy.strong_count() == 0);
        let mut stage = match free {
            Some(i) => self.free.swap_remove(i),
            None => Stage::new(gpu)?,
        };
        stage.busy = graph.recording();

        let mut blocks: Vec<[u32; 2]> = Vec::new();
        let heads = items.len() as u32;
        for (i, item) in items.iter_mut().enumerate() {
            item.show.index = i as u32;
            (item.show.counts, item.show.blocks) = (blocks.len() as u32, item.blocks);
            blocks.extend((0..item.blocks).map(|block| [i as u32, block]));
        }
        let shown = blocks.len() as u32;
        let mut digits = 0;
        for (i, item) in items.iter_mut().enumerate().filter(|(_, item)| item.sorted) {
            let own = (item.blocks * BLOCK).div_ceil(SORTED);
            (item.show.sorted, item.show.tally, item.show.tally_blocks) = (1, digits, own);
            digits += own * DIGITS;
            blocks.extend((0..own).map(|block| [i as u32, block]));
        }
        let sorted = blocks.len() as u32 - shown;

        // Which numbers are added up: those of the blocks with an end, then the digits.
        let mut next = shown + 1;
        let counts = levels(0, shown + 1, &mut next);
        let tally = next;
        next += digits;
        let tallies = levels(tally, digits, &mut next);
        let mut work = Work::default();
        let base = Job { heads, tally, ..Job::default() };
        work.each(&self.mark, 0, base, 0, shown);
        work.scan(&self.gather, &self.spread, 0, &counts);
        work.each(&self.pack, 0, base, 0, shown);
        work.each(&self.command, 0, base, 0, heads);
        if sorted > 0 {
            for round in 0..2 {
                let base = Job { shift: 20 + 6 * round, ..base };
                work.each(&self.tally, round as usize, base, shown, sorted);
                work.scan(&self.gather, &self.spread, round as usize, &tallies);
                work.each(&self.move_items, round as usize, base, shown, sorted);
            }
        }

        let shows: Vec<_> = items.iter().chain(casts.iter().map(|cast| &cast.item)).map(|item| item.show).collect();
        let mut new = enlarge(gpu, &mut stage.shows, "particle draws", shows.len() as u64 * 256)?;
        new |= enlarge(gpu, &mut stage.blocks, "seen particle blocks", blocks.len() as u64 * 8)?;
        new |= enlarge(gpu, &mut stage.sums, "particle sums", u64::from(next) * 4)?;
        for order in &mut stage.order {
            new |= enlarge(gpu, order, "particle order", u64::from(heads + shown * BLOCK) * 4)?;
        }
        new |= enlarge(gpu, &mut stage.commands, "particle commands", u64::from(heads) * 16)?;
        new |= enlarge(gpu, &mut stage.jobs, "particle jobs", work.jobs.len() as u64 * STRIDE)?;
        stage.revision += u64::from(new);
        gpu.queue.write_buffer(&stage.eye, 0, bytemuck::bytes_of(eye));
        (stage.items, stage.casts) = (items, casts);
        if stage.is_empty() {
            return Ok(stage);
        }
        gpu.queue.write_buffer(&stage.shows, 0, bytemuck::cast_slice(&shows));
        gpu.queue.write_buffer(&stage.blocks, 0, bytemuck::cast_slice(&blocks));
        gpu.queue.write_buffer(&stage.jobs, 0, &strided(work.jobs.iter().map(|w| w.job)));
        self.bind(gpu, store, textures, &mut stage);
        if stage.items.is_empty() {
            return Ok(stage);
        }
        // The number behind the last block has to be 0, so that it becomes the sum of all.
        graph.encoder.clear_buffer(&stage.sums, u64::from(shown) * 4, Some(4));
        let groups = stage.orders.as_ref().map(|(_, groups)| groups).expect("just bound");
        let mut pass = graph.compute("particle order");
        for (i, w) in work.jobs.iter().enumerate() {
            pass.set_pipeline(w.pipeline);
            pass.set_bind_group(0, &groups[w.round], &[i as u32 * STRIDE as u32]);
            pass.dispatch_workgroups(w.groups, 1, 1);
        }
        drop(pass);
        Ok(stage)
    }

    fn bind(&self, gpu: &Gpu, store: &Store, textures: &[TextureView], stage: &mut Stage) {
        let key = stage.revision << 32 | store.revision;
        if stage.orders.as_ref().is_none_or(|(old, _)| *old != key) {
            let group = |order: &Buffer, spare: &Buffer| {
                let buffers = [
                    &store.particles,
                    &store.kinds,
                    &stage.shows,
                    &stage.blocks,
                    &stage.sums,
                    order,
                    spare,
                    &stage.commands,
                    &stage.eye,
                ];
                let mut entries: Vec<_> = buffers
                    .iter()
                    .enumerate()
                    .map(|(i, b)| BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() })
                    .collect();
                entries.push(BindGroupEntry { binding: 9, resource: part::<Job>(&stage.jobs) });
                gpu.device.create_bind_group(&BindGroupDescriptor {
                    label: Some("particle order"),
                    layout: &self.layout,
                    entries: &entries,
                })
            };
            let [a, b] = &stage.order;
            stage.orders = Some((key, [group(a, b), group(b, a)]));
        }
        if stage.groups.0 != key {
            stage.groups = (key, BTreeMap::new());
        }
        for item in stage.items.iter().chain(stage.casts.iter().map(|cast| &cast.item)) {
            let (texture, repeat) = (item.texture, item.repeat);
            stage.groups.1.entry((texture, repeat)).or_insert_with(|| {
                let table = BindingResource::Buffer(BufferBinding {
                    buffer: &store.tables,
                    offset: 0,
                    size: BufferSize::new(TABLE),
                });
                let resources = [
                    store.particles.as_entire_binding(),
                    store.points.as_entire_binding(),
                    stage.order[0].as_entire_binding(),
                    stage.eye.as_entire_binding(),
                    part::<Show>(&stage.shows),
                    part::<Kind>(&store.kinds),
                    table,
                    BindingResource::TextureView(&textures[texture]),
                    BindingResource::Sampler(&self.samplers[usize::from(repeat)]),
                ];
                let entries: Vec<_> = resources
                    .into_iter()
                    .enumerate()
                    .map(|(i, resource)| BindGroupEntry { binding: i as u32, resource })
                    .collect();
                gpu.device.create_bind_group(&BindGroupDescriptor {
                    label: Some("particles"),
                    layout: &self.draw_layout,
                    entries: &entries,
                })
            });
        }
    }
}
/// Bytes of a table that the shader reads: 8 colours and 128 pairs.
const TABLE: u64 = 264 * 16;

impl Stage {
    fn new(gpu: &Gpu) -> Result<Self> {
        let list = BufferUsages::STORAGE;
        let order = || buffer(gpu, "particle order", 4096, list);
        Ok(Self {
            busy: Weak::new(),
            eye: buffer(gpu, "particle eye", size_of::<Eye>() as u64, BufferUsages::UNIFORM)?,
            shows: buffer(gpu, "particle draws", 4096, list | BufferUsages::UNIFORM)?,
            blocks: buffer(gpu, "seen particle blocks", 4096, list)?,
            sums: buffer(gpu, "particle sums", 4096, list)?,
            order: [order()?, order()?],
            commands: buffer(gpu, "particle commands", 1024, list | BufferUsages::INDIRECT)?,
            jobs: buffer(gpu, "particle jobs", 16 * STRIDE, BufferUsages::UNIFORM)?,
            revision: 0,
            orders: None,
            groups: (0, BTreeMap::new()),
            items: Vec::new(),
            casts: Vec::new(),
        })
    }
    fn is_empty(&self) -> bool {
        self.items.is_empty() && self.casts.is_empty()
    }
    /// Draw an item. The pipeline, and for a mesh its vertices, are set already.
    pub fn draw(&self, pass: &mut RenderPass<'_>, index: usize) {
        if self.set(pass, &self.items[index], index) {
            pass.draw_indirect(&self.commands, index as u64 * 16);
        }
    }
    /// The same for one of the shadows.
    pub fn cast(&self, pass: &mut RenderPass<'_>, index: usize) {
        let Cast { item, capacity, .. } = &self.casts[index];
        if self.set(pass, item, self.items.len() + index) {
            let first = item.show.first_vertex;
            pass.draw(first..first + item.show.vertices, 0..*capacity);
        }
    }
    fn set(&self, pass: &mut RenderPass<'_>, item: &Item, index: usize) -> bool {
        let group = self.groups.1.get(&(item.texture, item.repeat));
        let offsets = [index as u32 * 256, item.show.kind * size_of::<Kind>() as u32, item.table * 16];
        group.iter().for_each(|group| pass.set_bind_group(1, *group, &offsets));
        group.is_some()
    }
}

/// Where numbers are added up, and where the sums of 256 of them go, until there is one sum.
fn levels(input: u32, count: u32, next: &mut u32) -> Vec<Job> {
    let mut all = Vec::new();
    let (mut input, mut count) = (input, count);
    while count > 0 {
        let groups = count.div_ceil(256);
        all.push(Job { input, count, output: *next, ..Job::default() });
        (input, count) = (*next, groups);
        *next += groups;
        if groups == 1 {
            break;
        }
    }
    all
}
struct Dispatch<'a> {
    pipeline: &'a ComputePipeline,
    round: usize,
    job: Job,
    groups: u32,
}
#[derive(Default)]
struct Work<'a> {
    jobs: Vec<Dispatch<'a>>,
}
impl<'a> Work<'a> {
    fn each(&mut self, pipeline: &'a ComputePipeline, round: usize, base: Job, first: u32, count: u32) {
        let mut done = 0;
        while done < count {
            let groups = (count - done).min(GROUPS);
            self.jobs.push(Dispatch { pipeline, round, job: Job { first: first + done, ..base }, groups });
            done += groups;
        }
    }
    fn scan(&mut self, up: &'a ComputePipeline, down: &'a ComputePipeline, round: usize, levels: &[Job]) {
        let groups = |job: &Job| job.count.div_ceil(256);
        self.jobs.extend(levels.iter().map(|job| Dispatch { pipeline: up, round, job: *job, groups: groups(job) }));
        let rest = levels.iter().rev().skip(1);
        self.jobs.extend(rest.map(|job| Dispatch { pipeline: down, round, job: *job, groups: groups(job) }));
    }
}
