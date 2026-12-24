//! Bends the vertices of figures on the graphics card, before the passes that draw them.
//!
//! The figures of one surface stand side by side in a few buffers, so one dispatch bends many of them, and
//! each is drawn like any mesh, with its own first vertex.
use super::world::{Part, load_apart, upload_for};
use super::{Gpu, Graph, materials::Attributes, weld};
use crate::{Mesh, skin::Rest};
use agentengine_core::{Fault, Result, Vec3};
use agentengine_gpu::{Pipeline, Pipelines, initialized, wgpu::*};
use std::collections::HashMap;
use std::mem::size_of;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

/// Most figures in one buffer.
const ROOM: u32 = 64;
/// Numbers per vertex in the source: position, normal, tangent, joints and weights.
const WORDS: usize = 9;
/// Numbers per vertex and morph target: the offsets of position and normal.
const OFFSET: usize = 6;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// All figures on the card.
#[derive(Default)]
pub struct Skins {
    /// By skin, surface, and whether its triangles keep their order.
    herds: Mutex<HashMap<(usize, usize, bool), Herd>>,
    tools: Option<Arc<Tools>>,
}

struct Tools {
    pipeline: ComputePipeline,
    layout: BindGroupLayout,
    /// Buffers for poses, each with the recording that uses it.
    poses: Mutex<Vec<(Buffer, Weak<()>)>>,
}

/// The figures of one surface.
struct Herd {
    skin: Weak<Rest>,
    /// What stays the same for all of them: colours, texture coordinates and indices.
    still: Part,
    shape: Arc<Shape>,
    flocks: Vec<Arc<Flock>>,
}

struct Shape {
    tools: Arc<Tools>,
    /// The vertices without a pose, then the morph targets.
    source: Buffer,
    vertices: u32,
}

/// Room for some figures in one buffer: all positions, then all other attributes, then the indices.
struct Flock {
    number: u64,
    buffer: Buffer,
    room: u32,
    free: Mutex<Vec<u32>>,
}

/// The place of one figure. Dropping it makes room for another one.
pub struct Place {
    mesh: Mesh,
    shape: Arc<Shape>,
    flock: Arc<Flock>,
    slot: u32,
    /// The recording that bent it last, and to which pose. Only within the same one it can be left out: a
    /// recording may be abandoned, and nobody hears of it.
    done: Mutex<(Weak<()>, u64)>,
}

impl Place {
    pub fn first_vertex(&self) -> u32 {
        self.slot * self.shape.vertices
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        lock(&self.flock.free).push(self.slot);
    }
}

impl Flock {
    fn is_empty(&self) -> bool {
        lock(&self.free).len() == self.room as usize
    }
}

impl Skins {
    pub fn pipelines(&self) -> usize {
        usize::from(self.tools.is_some())
    }

    pub fn bytes(&self) -> u64 {
        let herds = lock(&self.herds);
        let one = |herd: &Herd| {
            let flocks = herd.flocks.iter().map(|flock| flock.buffer.size()).sum::<u64>();
            herd.still.geometry.size() + herd.shape.source.size() + flocks
        };
        herds.values().map(one).sum()
    }

    /// Make the pipeline once, while the first scene loads, and let go of what nobody needs.
    pub fn prepare(&mut self, gpu: &Gpu) -> Result<()> {
        if self.tools.is_none() {
            self.tools = Some(Arc::new(Tools::new(gpu)?));
        }
        let herds = self.herds.get_mut().unwrap_or_else(PoisonError::into_inner);
        herds.retain(|_, herd| herd.skin.strong_count() > 0);
        for herd in herds.values_mut() {
            // One empty buffer stays for those who come back.
            let mut spare = herd.flocks.iter().any(|flock| !flock.is_empty() && !lock(&flock.free).is_empty());
            herd.flocks.retain(|flock| !flock.is_empty() || !std::mem::replace(&mut spare, true));
        }
        Ok(())
    }

    /// Find a place for a surface of a figure.
    pub fn add(&self, gpu: &Gpu, mesh: &Mesh, surface: usize, sorted: bool) -> Result<Part> {
        let (Some(bent), Some(tools)) = (mesh.bent(), &self.tools) else {
            return Err(Fault::new("Figures are not ready"));
        };
        let mut herds = lock(&self.herds);
        let key = (Arc::as_ptr(&bent.rest) as usize, surface, sorted);
        let herd = match herds.entry(key) {
            std::collections::hash_map::Entry::Occupied(known) => known.into_mut(),
            std::collections::hash_map::Entry::Vacant(new) => {
                new.insert(Herd::new(gpu, tools.clone(), &bent.rest, surface, sorted)?)
            }
        };
        let taken = herd.flocks.iter().find_map(|flock| Some((flock.clone(), lock(&flock.free).pop()?)));
        let (flock, slot) = match taken {
            Some(taken) => taken,
            None => {
                let flock = Arc::new(herd.grow(gpu)?);
                herd.flocks.push(flock.clone());
                let slot = lock(&flock.free).pop().unwrap_or(0);
                (flock, slot)
            }
        };
        let parts = herd.parts(flock.room);
        let (buffer, shape) = (flock.buffer.clone(), herd.shape.clone());
        let place = Place { mesh: mesh.clone(), shape, flock, slot, done: Mutex::default() };
        Ok(herd.still.at(buffer, parts, place))
    }
}

impl Herd {
    fn new(gpu: &Gpu, tools: Arc<Tools>, rest: &Arc<Rest>, surface: usize, sorted: bool) -> Result<Self> {
        let (own, shape) = (&rest.surfaces[surface], &rest.mesh.surfaces()[surface]);
        let weights: Vec<[u16; 4]> = own.weights.iter().map(|w| sixteen_bits(*w)).collect();
        let count = weights.len();
        // Vertices that lie together now may part in a pose.
        let mut apart = weld::same(count, |i| (own.joints[i], weights[i]));
        for target in own.morphs.iter().filter(|target| !target.is_empty()) {
            let bits = |v: Vec3| v.to_array().map(f32::to_bits);
            apart = weld::same(count, |i| (apart[i], bits(target[i].0), bits(target[i].1)));
        }
        let loaded = load_apart(shape, sorted, &apart)?;
        let vertices = loaded.kept.len();
        let mut source: Vec<u32> = Vec::with_capacity(vertices * (WORDS + OFFSET * rest.targets));
        for ((position, look), kept) in loaded.positions.iter().zip(&loaded.rest).zip(&loaded.kept) {
            let kept = *kept as usize;
            source.extend(position.map(f32::to_bits));
            source.extend([bytemuck::cast::<_, u32>(look.normal), bytemuck::cast(look.tangent)]);
            source.extend(bytemuck::cast::<_, [u32; 2]>(own.joints[kept]));
            source.extend(bytemuck::cast::<_, [u32; 2]>(weights[kept]));
        }
        for target in &own.morphs {
            for kept in &loaded.kept {
                let (offset, normal) = target.get(*kept as usize).copied().unwrap_or_default();
                source.extend(offset.to_array().into_iter().chain(normal.to_array()).map(f32::to_bits));
            }
        }
        let source = initialized(gpu, "skin", bytemuck::cast_slice(&source), BufferUsages::STORAGE)?;
        if source.size() > gpu.device.limits().max_storage_buffer_binding_size {
            return Err(Fault::new("The skin is too large for the graphics card").fix("Use fewer morph targets"));
        }
        let still = upload_for(&gpu.device, loaded, BufferUsages::COPY_SRC)?;
        let shape = Arc::new(Shape { tools, source, vertices: vertices as u32 });
        Ok(Self { skin: Arc::downgrade(rest), still, shape, flocks: Vec::new() })
    }

    /// Where the attributes and the indices begin in a buffer for this many figures.
    fn parts(&self, room: u32) -> [u64; 2] {
        let count = u64::from(self.shape.vertices) * u64::from(room);
        let attributes = count * size_of::<[f32; 3]>() as u64;
        [attributes, attributes + count * size_of::<Attributes>() as u64]
    }

    /// Twice as much room as before.
    fn grow(&self, gpu: &Gpu) -> Result<Flock> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let limits = gpu.device.limits();
        let limit = limits.max_buffer_size.min(limits.max_storage_buffer_binding_size);
        let still = &self.still;
        let indices = still.geometry.size() - still.indices;
        let size = |room: u32| self.parts(room)[1] + indices;
        let mut room = self.flocks.iter().map(|flock| flock.room).sum::<u32>().clamp(1, ROOM);
        while room > 1 && size(room) > limit {
            room /= 2;
        }
        if size(room) > limit {
            return Err(Fault::new("A figure exceeds the buffer limit of the graphics card"));
        }
        gpu.check()?;
        let device = &gpu.device;
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("figures"),
            size: size(room),
            usage: BufferUsages::STORAGE | BufferUsages::VERTEX | BufferUsages::INDEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // What no pose changes is written here once. This goes to the card now, so no recording that comes to
        // nothing can lose it.
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("figures") });
        let ([first, end], length) = (self.parts(room), still.indices - still.attributes);
        for slot in 0..u64::from(room) {
            encoder.copy_buffer_to_buffer(&still.geometry, still.attributes, &buffer, first + slot * length, length);
        }
        encoder.copy_buffer_to_buffer(&still.geometry, still.indices, &buffer, end, indices);
        gpu.queue.submit([encoder.finish()]);
        gpu.check()?;
        let free = Mutex::new((0..room).rev().collect());
        Ok(Flock { number: NEXT.fetch_add(1, Ordering::Relaxed), buffer, room, free })
    }
}

/// Weights that add up to 65535, so that a figure at rest is exactly the mesh.
fn sixteen_bits(weights: [f32; 4]) -> [u16; 4] {
    let mut out = weights.map(|w| (w * 65535.) as u16);
    let missing = 65535 - out.iter().map(|w| u32::from(*w)).sum::<u32>().min(65535);
    let widest = (0..4).fold(0, |a, b| if out[b] > out[a] { b } else { a });
    out[widest] = (u32::from(out[widest]) + missing).min(65535) as u16;
    out
}

impl Tools {
    fn new(gpu: &Gpu) -> Result<Self> {
        let entry = |binding, read_only| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::COMPUTE,
            ty: BindingType::Buffer {
                ty: BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("figures"),
            entries: &[entry(0, true), entry(1, true), entry(2, true), entry(3, false)],
        });
        let whole = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("figures"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let mut pipelines = Pipelines::default();
        pipelines.declare_embedded("bend", "skin.wgsl", include_str!("skin.wgsl"), move |device, module, cache| {
            Pipeline::Compute(device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some("bend"),
                module,
                cache,
                layout: Some(&whole),
                entry_point: Some("bend"),
                compilation_options: Default::default(),
            }))
        })?;
        pipelines.load(gpu)?;
        let Pipeline::Compute(pipeline) = pipelines.get("bend")? else { unreachable!() };
        Ok(Self { pipeline: pipeline.clone(), layout, poses: Mutex::default() })
    }

    /// A buffer that no open recording uses. The queue keeps the order of writes and pictures.
    fn poses(&self, gpu: &Gpu, bytes: &[u8], recording: &Weak<()>) -> Buffer {
        let mut pool = lock(&self.poses);
        let fits =
            |(buffer, user): &(Buffer, Weak<()>)| user.strong_count() == 0 && buffer.size() >= bytes.len() as u64;
        let i = pool.iter().position(fits).unwrap_or_else(|| {
            // One that is too small has served its time.
            pool.retain(|(_, user)| user.strong_count() > 0);
            let buffer = gpu.device.create_buffer(&BufferDescriptor {
                label: Some("poses"),
                size: (bytes.len() as u64).next_power_of_two().max(65536),
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            pool.push((buffer, Weak::new()));
            pool.len() - 1
        });
        pool[i].1 = recording.clone();
        gpu.queue.write_buffer(&pool[i].0, 0, bytes);
        pool[i].0.clone()
    }
}

/// Bend figures to the poses that they have now.
pub fn bend(gpu: &Gpu, graph: &mut Graph, mut places: Vec<&Place>) -> Result<()> {
    places.sort_unstable_by_key(|place| (place.flock.number, place.slot));
    places.dedup_by_key(|place| (place.flock.number, place.slot));
    let recording = graph.recording();
    let mut rows: Vec<[u32; 4]> = Vec::new();
    // Where the pose of each figure lies in the rows. Its surfaces share it.
    let mut poses: HashMap<usize, ([u32; 3], u64)> = HashMap::new();
    let mut work: Vec<(&Place, [u32; 4])> = Vec::with_capacity(places.len());
    for place in places {
        let Some(bent) = place.mesh.bent() else { continue };
        let ([joints, morphs, count], revision) = *poses.entry(place.mesh.key()).or_insert_with(|| {
            let now = bent.now();
            let joints = rows.len() as u32;
            rows.extend(now.joints.iter().flatten().map(|row| row.map(f32::to_bits)));
            let morphs = rows.len() as u32;
            rows.extend(now.morphs.iter().map(|(target, weight)| [*target, weight.to_bits(), 0, 0]));
            ([joints, morphs, now.morphs.len() as u32], now.revision)
        });
        let mut done = lock(&place.done);
        if done.1 != revision || !done.0.ptr_eq(&recording) {
            *done = (recording.clone(), revision);
            work.push((place, [place.slot, joints, morphs, count]));
        }
    }
    let Some((first, _)) = work.first() else { return Ok(()) };
    let tools = first.shape.tools.clone();

    let limits = gpu.device.limits();
    let step = (limits.min_storage_buffer_offset_alignment as usize).div_ceil(16).max(1);
    let mut jobs = Vec::new();
    for flock in work.chunk_by(|a, b| a.0.flock.number == b.0.flock.number) {
        rows.resize(rows.len().next_multiple_of(step), [0; 4]);
        let (start, place) = (rows.len(), flock[0].0);
        let vertices = place.shape.vertices;
        rows.push([vertices, vertices * place.flock.room * 3, vertices * WORDS as u32, flock.len() as u32]);
        rows.extend(flock.iter().map(|(_, row)| *row));
        jobs.push((place, start..rows.len(), flock.len() as u32));
    }
    let bytes: &[u8] = bytemuck::cast_slice(&rows);
    if bytes.len() as u64 > limits.max_storage_buffer_binding_size {
        return Err(Fault::new("Too many figures in one picture").fix("Show fewer, or give their models fewer bones"));
    }
    let poses = tools.poses(gpu, bytes, &recording);
    let mut pass = graph.compute("figures");
    pass.set_pipeline(&tools.pipeline);
    for (place, range, figures) in jobs {
        let job = BufferBinding {
            buffer: &poses,
            offset: range.start as u64 * 16,
            size: BufferSize::new(range.len() as u64 * 16),
        };
        let resources = [
            place.shape.source.as_entire_binding(),
            BindingResource::Buffer(job),
            poses.as_entire_binding(),
            place.flock.buffer.as_entire_binding(),
        ];
        let entries: Vec<_> =
            (0..).zip(resources).map(|(binding, resource)| BindGroupEntry { binding, resource }).collect();
        let group = gpu.device.create_bind_group(&BindGroupDescriptor {
            label: Some("figures"),
            layout: &tools.layout,
            entries: &entries,
        });
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(place.shape.vertices.div_ceil(64), figures, 1);
    }
    Ok(())
}
