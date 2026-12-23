//! GPU visibility bins for a rigid assembly of independently transformed parts.
use agentengine_core::{Basis, Fault, Result, Vec3};
use agentengine_gpu::{DEPTH, Gpu, Graph, HDR, Pipeline, Pipelines, Storage, Uploads, texture};
use bytemuck::{Pod, Zeroable};
use std::collections::BTreeMap;
use wgpu::*;

#[repr(C)]
#[derive(Debug, Copy, Clone, Pod, Zeroable)]
pub struct Part {
    pub center: [f32; 3],
    pub mesh: u32,
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub material: u32,
    pub paint: u32,
    pub damage: f32,
    pub radius: f32,
    /// Set only for a solid cell fully covered on all sides by opaque neighbours.
    pub enclosed: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}
pub struct MeshSet {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub meshes: Vec<Mesh>,
}
pub struct Mesh {
    pub levels: Vec<Level>,
    pub blended: bool,
}
pub struct Level {
    pub indices: std::ops::Range<u32>,
    pub min_pixels: f32,
}
fn bind(d: &Device, layout: &BindGroupLayout, resources: &[BindingResource<'_>]) -> BindGroup {
    let entries: Vec<_> =
        resources.iter().enumerate().map(|(i, r)| BindGroupEntry { binding: i as u32, resource: r.clone() }).collect();
    d.create_bind_group(&BindGroupDescriptor { label: None, layout, entries: &entries })
}

fn init<T: Pod>(gpu: &Gpu, label: &str, data: &[T], usage: BufferUsages) -> Result<Buffer> {
    agentengine_gpu::initialized(gpu, label, bytemuck::cast_slice(data), usage)
}
pub struct Materials {
    /// Metallic factor, specular exponent, emission, alpha.
    pub parameters: [[f32; 4]; 8],
    pub plates: [[u8; 256]; 8],
}
mod renderer;
pub use renderer::{Formats, Renderer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    Shadow,
    Opaque,
    Blended,
}

/// Axes and offset in ship space. Positive split marks an orthographic light.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct View {
    pub origin: [f32; 3],
    pub mode: u32,
    pub right: [f32; 3],
    pub sx: f32,
    pub up: [f32; 3],
    pub sy: f32,
    pub forward: [f32; 3],
    count: u32,
    pub sun: [f32; 3],
    pub focal: f32,
    pub near: f32,
    pub far: f32,
    pub split: f32,
    lights: u32,
    pub atlas: [f32; 4],
    pub bias: f32,
    pub normal_bias: f32,
    encoded: u32,
    padding: u32,
}
impl View {
    /// The camera basis has right, up and back columns in world coordinates.
    pub fn relative(ship: [f64; 3], rotation: Basis, eye: [f64; 3], camera: Basis, sun: Vec3) -> Self {
        let inv = rotation.transposed();
        let origin =
            std::array::from_fn(|i| (0..3).map(|j| f64::from(inv.rows[i][j]) * (ship[j] - eye[j])).sum::<f64>() as f32);
        let axes = inv * camera;
        Self {
            origin,
            right: axes.column(0).to_array(),
            up: axes.column(1).to_array(),
            forward: (-axes.column(2)).to_array(),
            sun: (inv * sun).to_array(),
            near: 0.1,
            far: 10000.,
            sx: 1.,
            sy: 1.,
            focal: 1.,
            mode: 2,
            atlas: [0., 0., 1., 1.],
            ..Self::zeroed()
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Draw {
    indices: u32,
    count: u32,
    first: u32,
    base: i32,
    start: u32,
}
struct Slot {
    frame: Storage,
    visible: Buffer,
    order: Buffer,
    indirect: Buffer,
    compute: BindGroup,
    render: BindGroup,
}
impl Slot {
    fn new(gpu: &Gpu, r: &Renderer, parts: &Storage, lights: &Storage, capacity: u64, order: &[u32]) -> Result<Self> {
        let d = &gpu.device;
        let buffer = |size, usage| {
            d.create_buffer(&BufferDescriptor {
                label: Some("visibility"),
                size,
                usage: BufferUsages::STORAGE | usage,
                mapped_at_creation: false,
            })
        };
        let frame = Storage::new(gpu, size_of::<View>() as u64, BufferUsages::UNIFORM)?;
        let order = init(gpu, "slot order", order, BufferUsages::STORAGE | BufferUsages::COPY_DST)?;
        let visible = buffer(capacity, if cfg!(test) { BufferUsages::COPY_SRC } else { BufferUsages::empty() });
        let indirect = buffer(
            (r.commands.len() * size_of::<Draw>()) as u64,
            BufferUsages::INDIRECT | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
        );
        let common =
            [frame.buffer().as_entire_binding(), parts.buffer().as_entire_binding(), visible.as_entire_binding()];
        let compute = bind(
            d,
            &r.compute,
            &[
                &common[..],
                &[
                    indirect.as_entire_binding(),
                    r.offsets.as_entire_binding(),
                    r.thresholds.as_entire_binding(),
                    order.as_entire_binding(),
                ],
            ]
            .concat(),
        );
        let render = bind(d, &r.render, &[&common[..], &[lights.buffer().as_entire_binding()]].concat());
        gpu.check()?;
        Ok(Self { frame, visible, order, indirect, compute, render })
    }
}
/// Editable slots. Keep holes so external handles remain stable across removals.
pub struct Instances {
    parts: Storage,
    uploads: Uploads,
    lights: Storage,
    mesh_ids: Vec<u32>,
    edits: BTreeMap<usize, Part>,
    centers: Vec<[f32; 3]>,
    order: Vec<u32>,
    blended: Vec<std::ops::Range<usize>>,
    counts: Vec<u32>,
    template: Option<Buffer>,
    slots: Vec<Slot>,
    atlas: Option<(TextureView, BindGroup)>,
    mesh_table: Buffer,
}
const EMPTY: u32 = u32::MAX;
fn validate(part: &Part, meshes: usize) -> Result<()> {
    if part.mesh as usize >= meshes
        || part.material >= 8
        || !part.center.iter().chain(&part.rotation).all(|x| x.is_finite())
        || !(0.0..=1.0).contains(&part.damage)
        || !part.radius.is_finite()
        || part.radius <= 0.
        || part.scale.iter().any(|s| !s.is_finite() || *s == 0.)
    {
        return Err(Fault::new("Invalid instance geometry or material"));
    }
    Ok(())
}
impl Instances {
    pub fn new(gpu: &Gpu, r: &Renderer, parts: &[Part]) -> Result<Self> {
        gpu.poll()?;
        if parts.is_empty() {
            return Err(Fault::new("Empty assembly"));
        }
        let mut counts = vec![0; r.meshes.len()];
        for p in parts {
            validate(p, counts.len())?;
            counts[p.mesh as usize] += 1;
        }
        let data = Storage::new(gpu, std::mem::size_of_val(parts) as u64, BufferUsages::empty())?;
        gpu.queue.write_buffer(data.buffer(), 0, bytemuck::cast_slice(parts));
        Ok(Self {
            parts: data,
            uploads: Uploads::new(gpu, 65536)?,
            lights: Storage::new(gpu, size_of::<View>() as u64, BufferUsages::empty())?,
            edits: BTreeMap::new(),
            centers: parts.iter().map(|p| p.center).collect(),
            order: vec![],
            blended: vec![],
            mesh_ids: parts.iter().map(|p| p.mesh).collect(),
            counts,
            template: None,
            slots: Vec::new(),
            atlas: None,
            mesh_table: r.offsets.clone(),
        })
    }

    /// Replace, append at len, or leave a vacant slot. Prepare uploads one 64-byte record per edit.
    pub fn update(&mut self, index: usize, part: Option<Part>) -> Result<()> {
        if index > self.mesh_ids.len() || (index == self.mesh_ids.len() && part.is_none()) {
            return Err(Fault::new("Invalid instance slot"));
        }
        if let Some(p) = part {
            validate(&p, self.counts.len())?;
        }
        let p = part.unwrap_or(Part { mesh: EMPTY, ..Part::zeroed() });
        self.edits.insert(index, p);
        if index == self.centers.len() {
            self.centers.push(p.center)
        } else {
            self.centers[index] = p.center
        }
        if index == self.mesh_ids.len() {
            self.mesh_ids.push(EMPTY);
        }
        let old = std::mem::replace(&mut self.mesh_ids[index], p.mesh);
        if old != p.mesh {
            if old != EMPTY {
                self.counts[old as usize] -= 1;
            }
            if p.mesh != EMPTY {
                self.counts[p.mesh as usize] += 1;
            }
            self.template = None;
        }
        Ok(())
    }

    fn bins(&mut self, gpu: &Gpu, r: &Renderer, n: usize) -> Result<()> {
        let mut size = 0u64;
        for (i, m) in r.meshes.iter().enumerate() {
            size += u64::from(m[1] - m[0]) * u64::from(self.counts[i]) * 4;
        }
        let max = gpu.device.limits().max_storage_buffer_binding_size;
        if size > max {
            return Err(Fault::new("Visibility bins exceed device limit"));
        }
        if self.template.is_none() {
            let mut commands = r.commands.clone();
            let mut start = 0;
            for (i, m) in r.meshes.iter().enumerate() {
                for cmd in &mut commands[m[0] as usize..m[1] as usize] {
                    cmd.start = start;
                    start += self.counts[i];
                }
            }
            // Fixed source order per bin. A single range covers all LODs of
            // a mesh. Only glass ranges need a different order for each eye.
            let mut lists = vec![vec![]; self.counts.len()];
            for (id, &mesh) in self.mesh_ids.iter().enumerate() {
                if mesh != EMPTY {
                    lists[mesh as usize].push(id as u32)
                }
            }
            let mut order = vec![0u32; commands.len() * 2];
            self.blended.clear();
            for (m, list) in r.meshes.iter().zip(lists) {
                let start = order.len();
                for i in m[0]..m[1] {
                    order[2 * i as usize] = start as u32;
                    order[2 * i as usize + 1] = list.len() as u32;
                }
                order.extend(list);
                if m[2] != 0 && order.len() > start {
                    self.blended.push(start..order.len());
                }
            }
            if order.len() as u64 * 4 > max
                || commands.len() > gpu.device.limits().max_compute_workgroups_per_dimension as usize
            {
                return Err(Fault::new("Too many visibility bins"));
            }
            self.order = order;
            self.template = Some(init(gpu, "draw template", &commands, BufferUsages::COPY_SRC)?);
            self.slots.clear();
        }
        if self.slots.iter().any(|s| s.visible.size() < size) {
            self.slots.clear();
        }
        while self.slots.len() < n {
            self.slots.push(Slot::new(
                gpu,
                r,
                &self.parts,
                &self.lights,
                size.max(4).next_power_of_two().min(max),
                &self.order,
            )?);
        }
        Ok(())
    }

    /// Record all uploads and visibility before opening the caller's passes.
    /// Each camera sees the light views in slice order, nearest split first.
    pub fn prepare<'a>(
        &'a mut self,
        gpu: &Gpu,
        r: &'a Renderer,
        graph: &mut Graph,
        views: &[View],
        atlas: &TextureView,
    ) -> Result<Prepared<'a>> {
        gpu.check()?;
        if r.offsets != self.mesh_table || views.is_empty() {
            return Err(Fault::new("Missing views or incompatible mesh table"));
        }
        let lights: Vec<_> = views.iter().copied().filter(|v| v.split > 0.).collect();
        let max = gpu.device.limits().max_storage_buffer_binding_size;
        if self.mesh_ids.len() as u64 * size_of::<Part>() as u64 > max
            || lights.len() as u64 * size_of::<View>() as u64 > max
        {
            return Err(Fault::new("Assembly exceeds storage limit"));
        }
        // Edits outlive the frame. Keep the old binding and dirty slots until
        // the independent growth and upload command stream has been submitted.
        if !self.edits.is_empty() {
            let mut pending = self.parts.clone();
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            let result = (|| -> Result<bool> {
                let mut grew = false;
                let mut edits = self.edits.iter().peekable();
                let mut run = vec![];
                while let Some((&start, &p)) = edits.next() {
                    run.clear();
                    run.push(p);
                    while let Some((_, &v)) = edits.next_if(|(i, _)| **i == start + run.len()) {
                        run.push(v)
                    }
                    grew |= pending.write(
                        gpu,
                        &mut encoder,
                        &mut self.uploads,
                        (start * size_of::<Part>()) as u64,
                        &run,
                    )?;
                }
                Ok(grew)
            })();
            self.uploads.finish(&encoder);
            let grew = result?;
            gpu.submit(encoder)?;
            if grew {
                self.parts = pending;
                self.slots.clear()
            }
            self.edits.clear();
        }
        let recorded = (|| -> Result<()> {
            if self.lights.write(gpu, &mut graph.encoder, &mut self.uploads, 0, &lights)? {
                self.slots.clear();
            }
            self.bins(gpu, r, views.len())?;
            if self.atlas.as_ref().is_none_or(|(a, _)| a != atlas) {
                self.atlas = Some((atlas.clone(), r.material_group(&gpu.device, atlas)));
            }
            let template = self.template.as_ref().expect("bins allocated");
            let slots = &mut self.slots[..views.len()];
            for (slot, mut view) in slots.iter_mut().zip(views.iter().copied()) {
                if view.split <= 0. {
                    for range in &self.blended {
                        let order = &mut self.order[range.clone()];
                        let depth = |&id: &u32| Vec3::from(self.centers[id as usize]).dot(view.forward.into());
                        order.sort_unstable_by(|a, b| depth(b).total_cmp(&depth(a)).then(a.cmp(b)));
                        let src = init(gpu, "glass order", order, BufferUsages::COPY_SRC)?;
                        graph.encoder.copy_buffer_to_buffer(&src, 0, &slot.order, range.start as u64 * 4, src.size());
                    }
                }
                view.count = self.mesh_ids.len() as u32;
                view.lights = lights.len() as u32;
                view.encoded = u32::from(r.formats.color == TextureFormat::Rgb10a2Unorm);
                slot.frame.write(gpu, &mut graph.encoder, &mut self.uploads, 0, &[view])?;
                graph.encoder.copy_buffer_to_buffer(template, 0, &slot.indirect, 0, template.size());
            }
            Ok(())
        })();
        self.uploads.finish(&graph.encoder);
        recorded?;
        let slots = &self.slots[..views.len()];
        let Pipeline::Compute(cull) = r.pipelines.get("cull")? else { unreachable!() };
        {
            let mut pass = graph.compute("cull");
            pass.set_pipeline(cull);
            for slot in slots.iter() {
                pass.set_bind_group(0, &slot.compute, &[]);
                pass.dispatch_workgroups(r.commands.len() as u32, 1, 1);
            }
        }
        gpu.check()?;
        Ok(Prepared { renderer: r, slots, materials: &self.atlas.as_ref().expect("atlas bound").1 })
    }

    pub fn triangles(&self, gpu: &Gpu, view: usize) -> Result<u64> {
        let indirect = &self.slots.get(view).ok_or_else(|| Fault::new("Invalid view"))?.indirect;
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let read = gpu.device.create_buffer(&BufferDescriptor {
            label: None,
            size: indirect.size(),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(indirect, 0, &read, 0, read.size());
        let data = gpu.map_read(&read, gpu.submit(encoder)?)?;
        let draws: &[Draw] = bytemuck::cast_slice(&data);
        Ok(draws.iter().map(|d| u64::from(d.count) * u64::from(d.indices / 3)).sum())
    }
}

pub struct Prepared<'a> {
    renderer: &'a Renderer,
    slots: &'a [Slot],
    materials: &'a BindGroup,
}
impl Prepared<'_> {
    pub fn draw(&self, pass: &mut RenderPass<'_>, view: usize, set: Set) -> Result<()> {
        let slot = self.slots.get(view).ok_or_else(|| Fault::new("Invalid view slot"))?;
        let r = self.renderer;
        let (name, start, end) = match set {
            Set::Shadow => ("shadow", 0, r.opaque),
            Set::Opaque => ("shade", 0, r.opaque),
            Set::Blended => ("blend", r.opaque, r.commands.len() as u32),
        };
        if start == end {
            return Ok(());
        }
        let Pipeline::Render(p) = r.pipelines.get(name)? else { unreachable!() };
        pass.set_pipeline(p);
        pass.set_bind_group(0, &slot.render, &[]);
        if set != Set::Shadow {
            pass.set_bind_group(1, self.materials, &[]);
        }
        pass.set_vertex_buffer(0, r.vertices.slice(..));
        pass.set_index_buffer(r.indices.slice(..), IndexFormat::Uint32);
        pass.multi_draw_indexed_indirect(&slot.indirect, u64::from(start) * size_of::<Draw>() as u64, end - start);
        Ok(())
    }
}
#[cfg(test)]
mod tests;
