use super::super::{
    Layouts,
    materials::{COMPACT, SHADOW},
};
use super::*;
use agentengine_gpu::{Graph, Pipeline, Pipelines, initialized};

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Block {
    header: [u32; 4],
    slots: [u32; 32],
}
#[derive(Default)]
pub(super) struct Builder {
    groups: Vec<Arc<Vec<u32>>>,
    blocks: u32,
    meshes: Vec<[u32; 12]>,
    commands: [Vec<[u32; 5]>; 4],
}
impl Builder {
    pub(super) fn add(
        &mut self,
        part: &Part,
        slots: &Arc<Vec<u32>>,
        output: u32,
        own: bool,
        draw: u32,
        margin: f32,
        bias: f32,
    ) -> Result<Range<u32>> {
        let count = slots.len() as u32;
        let first = self.commands[0].len() as u32;
        let levels = part.lods.len() as u32 + 1;
        if levels > 4 {
            return Err(Fault::new("Assembly surfaces support up to four detail levels"));
        }
        let mut mesh = [0; 12];
        mesh[..6].copy_from_slice(&[self.blocks, count.div_ceil(32), first, levels, output, count]);
        mesh[6] = draw;
        mesh[7] = margin.to_bits();
        mesh[11] = bias.to_bits();
        for (i, l) in part.lods.iter().enumerate() {
            mesh[8 + i] = ((1. / l.edge_length) as f32).to_bits()
        }
        for (i, commands) in self.commands.iter_mut().enumerate() {
            for t in std::iter::once(&part.triangles).chain(part.lods.iter().map(|l| &l.triangles)) {
                let r = if i == 0 || own { &t.look } else { &t.shape };
                commands.push([r.len() as u32, 0, r.start, part.base_vertex as u32, 0]);
            }
        }
        self.groups.push(slots.clone());
        self.blocks += count.div_ceil(32);
        self.meshes.push(mesh);
        Ok(first..first + levels)
    }
    pub(super) fn finish(
        self,
        gpu: &Gpu,
        id: crate::NodeId,
        data: &[Buffer; 2],
        previous: Option<&Compact>,
        instances: &Buffer,
        table: &Buffer,
        cache: &Option<Pipelines>,
        layouts: &Layouts,
    ) -> Result<Compact> {
        if !gpu.features.contains(Features::INDIRECT_FIRST_INSTANCE) {
            return Err(Fault::new("Assemblies require indirect first instance"));
        }
        let d = &gpu.device;
        let pipelines = cache.as_ref().expect("loaded");
        let blocks = self.blocks;
        let commands = self.commands[0].len() as u32;
        let init = |name, data: &[u8]| initialized(gpu, name, data, BufferUsages::STORAGE);
        let indirect = initialized(
            gpu,
            "assembly commands",
            bytemuck::cast_slice(&self.commands.concat()),
            BufferUsages::STORAGE | BufferUsages::INDIRECT | BufferUsages::COPY_SRC,
        )?;
        let views = initialized(gpu, "assembly views", &[0; 416 * 4], BufferUsages::STORAGE | BufferUsages::COPY_DST)?;
        let shared = previous.filter(|old| {
            old.groups.len() == self.groups.len() && old.groups.iter().zip(&self.groups).all(|(a, b)| Arc::ptr_eq(a, b))
        });
        let (indices, masks) = if let Some(old) = shared {
            (old.indices.clone(), old.masks.clone())
        } else {
            let mut rows = Vec::with_capacity(blocks as usize);
            for (mesh, slots) in self.groups.iter().enumerate() {
                for chunk in slots.chunks(32) {
                    let mut block = Block { header: [0, chunk.len() as u32, mesh as u32, 0], slots: [0; 32] };
                    block.slots[..chunk.len()].copy_from_slice(chunk);
                    rows.push(block);
                }
            }
            (
                init("blocks", bytemuck::cast_slice(&rows))?,
                d.create_buffer(&BufferDescriptor {
                    label: Some("masks"),
                    size: u64::from(blocks) * 4 * 32,
                    usage: BufferUsages::STORAGE,
                    mapped_at_creation: false,
                }),
            )
        };
        let [source, bounds] = data;
        let buffers = [
            &views,
            &indices,
            &init("mesh table", bytemuck::cast_slice(&self.meshes))?,
            bounds,
            &masks,
            &indirect,
            source,
            instances,
            table,
        ];
        let mut passes = vec![];
        let workgroups = [blocks, (self.meshes.len() as u32).div_ceil(32), blocks];
        for (stage, n) in workgroups.into_iter().enumerate() {
            let (name, bindings) = COMPACT[stage];
            let Pipeline::Compute(p) = pipelines.get(name)? else { unreachable!() };
            let entries = bindings
                .iter()
                .map(|&i| BindGroupEntry { binding: i as u32, resource: buffers[i].as_entire_binding() })
                .collect::<Vec<_>>();
            let group = d.create_bind_group(&BindGroupDescriptor {
                label: Some(name),
                layout: &layouts.compact[stage],
                entries: &entries,
            });
            passes.push((p.clone(), group, n));
        }
        gpu.check()?;
        Ok(Compact {
            id,
            groups: self.groups,
            indices,
            masks,
            passes,
            commands,
            blocks,
            indirect,
            views,
            issued: Vec::new(),
        })
    }
}
/// The lamps whose maps are drawn for this picture.
#[derive(Default)]
pub struct Lamps {
    /// Place and range.
    pub balls: Vec<[f32; 4]>,
    /// The most texels that something of one metre covers at a distance of one metre. 0 if no map is drawn.
    pub focal: f32,
}
pub(crate) struct Compact {
    pub id: crate::NodeId,
    groups: Vec<Arc<Vec<u32>>>,
    indices: Buffer,
    masks: Buffer,
    passes: Vec<(ComputePipeline, BindGroup, u32)>,
    pub commands: u32,
    pub issued: Vec<Range<u32>>,
    blocks: u32,
    pub indirect: Buffer,
    views: Buffer,
}
impl Compact {
    pub fn prepare(
        &self,
        gpu: &Gpu,
        pass: &mut ComputePass,
        view: &View,
        casters: &[Vec<Plane>; 3],
        width: u32,
        frames: &[Frame; 4],
        shadow_lines: u32,
        lamps: &Lamps,
    ) {
        let mut data = [[0u32; 104]; 4];
        let frustum = view.frustum(view.near, view.far);
        for (i, planes) in [&frustum.planes[..], &casters[0], &casters[1], &casters[2]].into_iter().enumerate() {
            let focal = if i == 0 {
                (f64::from(width) / (2. * view.width)) as f32
            } else if i == 3 {
                frames[i].clip[1][1] * super::super::SPOT_SIZE as f32 * 0.5
            } else {
                frames[i].clip[1][1] * shadow_lines as f32 * 0.5
            };
            let row = &mut data[i];
            row[..3].copy_from_slice(&frames[i].camera.map(f32::to_bits));
            row[3..8].copy_from_slice(&[
                focal.to_bits(),
                planes.len().min(24) as u32,
                u32::from(i == 1 || i == 2 || i == 0 && view.parallel),
                self.commands,
                self.blocks,
            ]);
            for (chunk, p) in row[8..].chunks_exact_mut(4).zip(planes) {
                chunk[..3].copy_from_slice(&p.normal.map(|v| (v as f32).to_bits()));
                chunk[3] = (p.d as f32).to_bits();
            }
        }
        if lamps.focal > 0. {
            // One list for all maps that are drawn, with the balls of their lamps for planes.
            let row = &mut data[3];
            // None at all keeps everything.
            let balls = Some(&lamps.balls).filter(|b| b.len() <= 24).map_or(&[][..], |b| b);
            row[3..8].copy_from_slice(&[lamps.focal.to_bits(), balls.len() as u32, 2, self.commands, self.blocks]);
            for (chunk, ball) in row[8..].chunks_exact_mut(4).zip(balls) {
                chunk.copy_from_slice(&ball.map(f32::to_bits));
            }
        }
        gpu.queue.write_buffer(&self.views, 0, bytemuck::cast_slice(&data));

        for (p, g, n) in &self.passes {
            pass.set_pipeline(p);
            pass.set_bind_group(0, g, &[]);
            pass.dispatch_workgroups(
                *n,
                if !casters[2].is_empty() || lamps.focal > 0. {
                    4
                } else {
                    // The camera, and the one or two maps of the sun.
                    1 + casters.iter().filter(|planes| !planes.is_empty()).count() as u32
                },
                1,
            );
        }
    }
}

pub(super) struct Motion {
    pub source: Buffer,
    pipeline: ComputePipeline,
    group: BindGroup,
    n: u32,
}
impl Motion {
    pub(super) fn new(
        gpu: &Gpu,
        cache: &mut Option<Pipelines>,
        local: &[Instance],
        instances: &Buffer,
        table: &Buffer,
        layouts: &Layouts,
    ) -> Result<Option<Self>> {
        let d = &gpu.device;
        if cache.is_none() {
            let mut pipelines = Pipelines::default();
            for ((name, _), group) in COMPACT.into_iter().zip(&layouts.compact) {
                let layout = d.create_pipeline_layout(&PipelineLayoutDescriptor {
                    label: Some(name),
                    bind_group_layouts: &[Some(group)],
                    immediate_size: 0,
                });
                pipelines.declare_embedded(
                    name,
                    "compact.wgsl",
                    include_str!("compact.wgsl"),
                    move |d, module, cache| {
                        Pipeline::Compute(d.create_compute_pipeline(&ComputePipelineDescriptor {
                            label: Some(name),
                            module,
                            cache,
                            layout: Some(&layout),
                            entry_point: Some(name),
                            compilation_options: Default::default(),
                        }))
                    },
                )?;
            }
            let empty = d.create_pipeline_layout(&PipelineLayoutDescriptor::default());
            pipelines.declare_embedded(
                "clear lamp",
                "clear.wgsl",
                include_str!("../lamps/clear.wgsl"),
                move |d, module, cache| {
                    Pipeline::Render(d.create_render_pipeline(&RenderPipelineDescriptor {
                        label: Some("clear lamp"),
                        layout: Some(&empty),
                        vertex: VertexState {
                            module,
                            entry_point: Some("vs"),
                            compilation_options: Default::default(),
                            buffers: &[],
                        },
                        primitive: Default::default(),
                        depth_stencil: Some(super::super::materials::depth_state(SHADOW, true, false)),
                        multisample: Default::default(),
                        fragment: None,
                        multiview_mask: None,
                        cache,
                    }))
                },
            )?;
            pipelines.load(gpu)?;
            *cache = Some(pipelines);
        }

        if local.is_empty() {
            return Ok(None);
        }
        let Pipeline::Compute(p) = cache.as_ref().expect("loaded").get("move_nodes")? else { unreachable!() };
        let source = initialized(
            gpu,
            "local instances",
            bytemuck::cast_slice(local),
            BufferUsages::STORAGE | BufferUsages::COPY_DST,
        )?;
        let entries = [&source, instances, table]
            .into_iter()
            .enumerate()
            .map(|(i, b)| BindGroupEntry { binding: 6 + i as u32, resource: b.as_entire_binding() })
            .collect::<Vec<_>>();
        let group = d.create_bind_group(&BindGroupDescriptor {
            label: Some("node motion"),
            layout: &layouts.compact[3],
            entries: &entries,
        });
        Ok(Some(Self { source, pipeline: p.clone(), group, n: (local.len() as u32).div_ceil(64) }))
    }
    pub(super) fn record(&self, graph: &mut Graph) {
        // A graph can be abandoned before submission. Every recording must
        // also initialise the slots of nodes that have never moved.
        let mut pass = graph.compute("node motion");
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.dispatch_workgroups(self.n, 1, 1);
    }
}
