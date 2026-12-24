//! The source arrays are indexed by stable part slot. Draw order and surface
//! membership may change without moving transforms or uploading them again.
use super::*;
use crate::{Assembly, Content, Mesh, NodeId, Scene};

/// Copies share their buffers. An update always writes the newest parts, a view is brought up to
/// date before it draws, and two views that share are never recorded for one submission.
#[derive(Clone, Default)]
pub(in crate::renderer) struct Assemblies {
    banks: HashMap<NodeId, Bank>,
}
#[derive(Clone, Default)]
struct Bank {
    identity: u64,
    revision: u64,
    generation: u64,
    buffers: Option<[Buffer; 2]>,
    capacity: usize,

    by_mesh: HashMap<usize, usize>,
    membership: Vec<Option<usize>>,
    groups: Vec<Group>,
}
#[derive(Clone)]
pub(in crate::renderer) struct Group {
    pub mesh: Mesh,
    pub slots: Arc<Vec<u32>>,
    resident: std::sync::OnceLock<Vec<Arc<Part>>>,
    lo: V3,
    hi: V3,
}
impl Group {
    pub fn bounds(&self) -> [f64; 6] {
        let [x, y, z] = self.lo;
        let [w, h, d] = sub(self.hi, self.lo);
        [x, y, z, w, h, d]
    }
}

impl Bank {
    fn prepare(gpu: &Gpu, a: &Assembly) -> Result<Self> {
        let parts = a.slots();
        let capacity = parts.len().max(1).next_power_of_two().min(Assembly::MAX);
        if (capacity * size_of::<Instance>()) as u64 > gpu.device.limits().max_storage_buffer_binding_size {
            return Err(Fault::new("Assembly source exceeds device capacity"));
        }
        let mut bank = Bank {
            identity: a.identity.0,
            revision: a.revision(),
            generation: a.generation,
            capacity,
            membership: vec![None; capacity],
            ..Default::default()
        };
        let mut source = vec![Instance::default(); capacity];
        let mut bounds = vec![[0.; 8]; capacity];
        for (slot, p) in parts.iter().enumerate() {
            bank.assign(slot, p.as_ref());
            (source[slot], bounds[slot]) = bank.pack(slot, p.as_ref());
        }
        let init = |name, bytes| {
            agentengine_gpu::initialized(gpu, name, bytes, BufferUsages::STORAGE | BufferUsages::COPY_DST)
        };
        bank.buffers =
            Some([init("assembly", bytemuck::cast_slice(&source))?, init("bounds", bytemuck::cast_slice(&bounds))?]);
        Ok(bank)
    }
    fn update(&mut self, gpu: &Gpu, a: &Assembly, edits: &[(u64, usize)], uploaded: &mut u64) {
        let parts = a.slots();
        if edits.is_empty() {
            return;
        }
        let mut slots = Vec::with_capacity(edits.len());
        if edits.len() > 2048 {
            self.regroup(parts, edits);
        } else {
            for &(_, slot) in edits {
                self.assign(slot, parts[slot].as_ref());
            }
        }
        slots.extend(edits.iter().map(|&(_, slot)| slot));
        slots.sort_unstable();
        slots.dedup();
        let [source, bounds] = self.buffers.clone().expect("uploaded assembly");
        let mut items = Vec::new();
        let mut spheres = Vec::new();
        for run in slots.chunk_by(|&a, &b| b == a + 1) {
            items.clear();
            spheres.clear();
            for &slot in run {
                let (item, sphere) = self.pack(slot, parts[slot].as_ref());
                items.push(item);
                spheres.push(sphere);
            }
            let start = run[0] as u64;
            gpu.queue.write_buffer(&source, start * size_of::<Instance>() as u64, bytemuck::cast_slice(&items));
            gpu.queue.write_buffer(&bounds, start * size_of::<[f32; 8]>() as u64, bytemuck::cast_slice(&spheres));
        }
        *uploaded += slots.len() as u64;
        self.revision = a.revision();
    }

    fn group(&mut self, mesh: &Mesh) -> usize {
        *self.by_mesh.entry(mesh.key()).or_insert_with(|| {
            self.groups.push(Group {
                mesh: mesh.clone(),
                slots: Default::default(),
                resident: Default::default(),
                lo: [f64::INFINITY; 3],
                hi: [f64::NEG_INFINITY; 3],
            });
            self.groups.len() - 1
        })
    }

    // A camera cut can exchange tens of thousands of plates for distant
    // strips. Apply membership in edit order, including the instant a group
    // becomes empty. Rebuild each affected sorted index array in one pass.
    fn regroup(&mut self, parts: &[Option<crate::Part>], edits: &[(u64, usize)]) {
        let mut counts: Vec<_> = self.groups.iter().map(|g| (g.slots.len(), false)).collect();
        for &(_, slot) in edits {
            let part = parts[slot].as_ref();
            if let Some(i) = self.membership[slot] {
                if part.is_some_and(|p| self.groups[i].mesh.same(&p.mesh)) {
                    continue;
                }
                counts[i].0 -= 1;
                counts[i].1 = true;
                if counts[i].0 == 0 {
                    self.by_mesh.remove(&self.groups[i].mesh.key());
                }
            }
            self.membership[slot] = part.map(|p| {
                let i = self.group(&p.mesh);
                if i == counts.len() {
                    counts.push((0, true));
                }
                counts[i].0 += 1;
                counts[i].1 = true;
                i
            });
        }
        let mut kept = 0;
        // Reuse the counts as one-based new indices. Zero denotes removal.
        for (group, (count, touched)) in self.groups.iter_mut().zip(&mut counts) {
            if *count == 0 {
                continue;
            }
            if *touched {
                group.slots = Arc::new(Vec::with_capacity(*count));
            }
            kept += 1;
            *count = kept;
        }
        let mut indices = counts.iter();
        self.groups.retain(|_| indices.next().unwrap().0 != 0);
        for index in self.by_mesh.values_mut() {
            *index = counts[*index].0 - 1;
        }
        for (slot, index) in self.membership.iter_mut().enumerate() {
            let Some(index) = index else {
                continue;
            };
            let (next, touched) = counts[*index];
            *index = next - 1;
            if touched {
                Arc::get_mut(&mut self.groups[*index].slots).unwrap().push(slot as u32);
            }
        }
    }

    fn assign(&mut self, slot: usize, part: Option<&crate::Part>) {
        let index = slot as u32;
        let same = self.membership[slot].is_some_and(|i| part.is_some_and(|p| self.groups[i].mesh.same(&p.mesh)));
        if same {
            return;
        }
        if let Some(old) = self.membership[slot].take() {
            let ids = Arc::make_mut(&mut self.groups[old].slots);
            ids.remove(ids.binary_search(&index).expect("occupied slot"));
            if ids.is_empty() {
                self.by_mesh.remove(&self.groups[old].mesh.key());
                self.groups.remove(old);
                for index in self.by_mesh.values_mut().chain(self.membership.iter_mut().flatten()) {
                    if *index > old {
                        *index -= 1;
                    }
                }
            }
        }
        let Some(p) = part else {
            return;
        };
        let i = self.group(&p.mesh);
        self.membership[slot] = Some(i);
        let ids = Arc::make_mut(&mut self.groups[i].slots);
        if ids.last().is_none_or(|&last| last < index) {
            ids.push(index);
        } else {
            ids.insert(ids.partition_point(|&s| s < index), index);
        }
    }

    fn pack(&mut self, slot: usize, part: Option<&crate::Part>) -> (Instance, [f32; 8]) {
        let Some(p) = part else { return Default::default() };
        let g = &mut self.groups[self.membership[slot].expect("occupied slot")];
        let mesh = &p.mesh;
        let b = mesh.bounds();
        let pose = Pose::from(p.instance.transform);
        let mut aabb = [0.; 6];
        aabb[..3].copy_from_slice(&b.position.to_array().map(f64::from));
        aabb[3..].copy_from_slice(&b.size.to_array().map(f64::from));
        let bounds = Bounds::new(&pose, &aabb, 0.);
        // A conservative outer box is sufficient. Exact per-part bounds
        // below are refreshed even on replacements that shrink the group.
        for axis in 0..3 {
            g.lo[axis] = g.lo[axis].min(bounds.min[axis]);
            g.hi[axis] = g.hi[axis].max(bounds.max[axis]);
        }
        let pack = |v: [f32; 4]| {
            let h = v.map(|f| u32::from(super::super::packing::half(f)));
            [h[0] | h[1] << 16, h[2] | h[3] << 16]
        };
        let instance = Instance {
            model: pose.rows(),
            color: pack(p.instance.color.to_array()),
            custom: pack(p.instance.custom),
            ..Default::default()
        };
        let [x, y, z] = instance.model;
        let scale = (0..3).map(|i| x[i] * x[i] + y[i] * y[i] + z[i] * z[i]).fold(0., f32::max).sqrt();
        let radius = b.position.abs().max((b.position + b.size).abs()).length() as f32;
        (instance, [x[3], y[3], z[3], radius, scale, 0., 0., 0.])
    }
}

impl Assemblies {
    pub fn groups(&self, id: NodeId) -> impl Iterator<Item = &Group> {
        self.banks[&id].groups.iter().filter(|g| !g.slots.is_empty())
    }
    pub(super) fn buffers(&self, id: NodeId) -> &[Buffer; 2] {
        self.banks[&id].buffers.as_ref().expect("uploaded assembly")
    }
    // Keep geometry alive along with the source arrays while a ship is hidden.
    pub(super) fn retain_geometry(&self, id: NodeId, mesh: &Mesh, parts: &[Arc<Part>]) {
        let bank = &self.banks[&id];
        bank.groups[bank.by_mesh[&mesh.key()]].resident.get_or_init(|| parts.to_vec());
    }
    /// A stable draw list may still need fresh colours or custom data. Which assemblies got them, or
    /// `None` if the list has to be made again.
    pub fn patch(&mut self, gpu: &Gpu, scene: &Scene, uploaded: &mut u64) -> Option<Vec<NodeId>> {
        let mut patched = vec![];
        for (&id, bank) in &mut self.banks {
            let Some(Content::Assembly(a)) = scene.get(id).map(|n| &n.content) else { continue };
            if bank.generation == a.generation && bank.revision != a.revision() {
                bank.update(gpu, a, a.changes_since(bank.revision)?, uploaded);
                patched.push(id);
            }
        }
        Some(patched)
    }
    pub fn sync(&mut self, gpu: &Gpu, scene: &Scene, layers: u32, uploaded: &mut u64) -> Result<()> {
        self.banks.retain(|&id,bank| {
            matches!(scene.get(id).map(|n|&n.content),Some(Content::Assembly(a)) if a.identity.0==bank.identity)
        });
        let mut ids = vec![];
        scene.visit(layers, |id, n, _| {
            if matches!(n.content, Content::Assembly(_)) {
                ids.push(id)
            }
        });
        let mut cold = Vec::new();
        for id in ids {
            let Content::Assembly(a) = &scene[id].content else { unreachable!() };
            let parts = a.slots();
            if let Some(bank) = self.banks.get_mut(&id)
                && bank.capacity >= parts.len()
                && let Some(edits) = a.changes_since(bank.revision)
            {
                bank.update(gpu, a, edits, uploaded);
                bank.generation = a.generation;
                continue;
            }
            cold.push((id, a));
        }
        // A distant hull is already present before boarding. Its plume
        // assemblies can still be hidden. Prepare those siblings in the same
        // loading job so switching cameras never has to map them.
        let large = cold.iter().any(|(_, a)| a.slots().len() >= 16_384);
        if large {
            let parents = cold.iter().filter_map(|(id, _)| scene.parent(*id)).collect::<std::collections::HashSet<_>>();
            for parent in parents {
                for &id in scene.children(parent) {
                    if let Content::Assembly(a) = &scene[id].content
                        && !scene[id].visible
                        && !self.banks.contains_key(&id)
                    {
                        cold.push((id, a));
                    }
                }
            }
        }
        let build = |&(_, a): &(NodeId, &Assembly)| Bank::prepare(gpu, a);
        let made = if large { jobs::map(&cold, build) } else { cold.iter().map(build).collect() };
        for ((id, a), bank) in cold.into_iter().zip(made) {
            *uploaded += a.slots().len() as u64;
            self.banks.insert(id, bank?);
        }
        Ok(())
    }
}
