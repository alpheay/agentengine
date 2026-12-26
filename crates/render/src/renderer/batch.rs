//! Snapshot of the visible resources and their slots for a draw list.
use super::world::Stream;
use crate::{Content, Environment, Instance, LampShadow, Light, Material, Mesh, NodeId, Pose, Scene, Shadow, View};
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};
/// Local bounds of the active copies before applying the node transform.
fn multimesh_bounds(mesh: &Mesh, items: &[Instance]) -> [f64; 6] {
    let b = mesh.bounds();
    let mut base = [0.; 6];
    base[..3].copy_from_slice(&b.position.to_array().map(f64::from));
    base[3..].copy_from_slice(&b.size.to_array().map(f64::from));
    if items.is_empty() {
        return base;
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for item in items {
        let bounds = crate::pose::Bounds::new(&item.transform.into(), &base, 0.);
        for axis in 0..3 {
            lo[axis] = lo[axis].min(bounds.min[axis]);
            hi[axis] = hi[axis].max(bounds.max[axis]);
        }
    }
    base[..3].copy_from_slice(&lo);
    base[3..].copy_from_slice(&crate::pose::sub(hi, lo));
    base
}
/// From where to where a node is drawn, and the margins of both ends.
fn range(node: &crate::Node) -> ([f64; 2], [f64; 2]) {
    let r = node.range.unwrap_or_default();
    ([r.begin, if r.end > 0. { r.end } else { f64::INFINITY }], [r.begin_margin, r.end_margin])
}
/// Whether a node only waits to be shown. Its mesh is made ready, but no list needs it.
pub fn asleep(node: &crate::Node) -> bool {
    node.range.is_some_and(|r| r.begin >= crate::Visibility::NEVER.begin)
}
#[derive(Clone)]
pub struct Object {
    pub id: NodeId,
    pub pose: Pose,
    pub mesh: usize,
    pub assembly: bool,
    pub slots: Option<std::sync::Arc<Vec<u32>>>,
    pub pass: usize,
    pub edited: u64,
    pub generation: u64,
    pub bounds_override: Option<agentengine_core::Aabb>,
    pub multimesh: Option<Arc<Vec<Instance>>>,
    /// The copies as the card takes them, for as long as they stay as they are.
    pub(super) rows: OnceLock<Arc<super::world::Rows>>,
    /// Copies that changed and are not on the card yet.
    pub changed: Vec<std::ops::Range<usize>>,
    /// Draws an older mesh until the node's own is ready.
    pub waiting: bool,
    pub materials: Vec<Option<usize>>,
    pub aabb: [f64; 6],
    pub layers: u32,
    pub cast_shadow: Shadow,
    pub plain_normals: bool,
    pub sorting_offset: f64,
    pub extra_cull_margin: f64,
    pub lod_bias: f64,
    pub priority: i32,
    pub range: [f64; 2],
    pub margins: [f64; 2],
}
/// A visible lamp.
#[derive(Clone, Copy)]
pub struct Lamp {
    pub id: NodeId,
    pub pose: Pose,
    pub layers: u32,
    pub light: Light,
    /// What `Node::casts` says.
    pub casts: Option<LampShadow>,
}
impl Lamp {
    fn new(id: NodeId, node: &crate::Node, pose: Pose, light: &Light) -> Self {
        Self { id, pose, layers: node.layers, light: *light, casts: node.casts }
    }
    /// The shadow it asks for in either way.
    pub fn shadow(&self) -> Option<LampShadow> {
        self.casts.or_else(|| self.light.spot.is_some_and(|s| s.shadow).then(LampShadow::default))
    }
}
#[derive(Default)]
pub struct Batch {
    pub assemblies: super::world::assembly::Assemblies,
    pub origin: [f64; 3],
    pub meshes: Vec<Mesh>,
    pub instances: Vec<Object>,
    pub materials: Vec<Material>,
    pub lamps: Vec<Lamp>,
    pub sky: Option<usize>,
    pub post: Option<usize>,
    pub environment: Environment,
}
impl Batch {
    pub fn new(
        scene: &Scene,
        view: &View,
        stream: &Stream,
        assemblies: super::world::assembly::Assemblies,
        previous: Option<&Self>,
    ) -> Self {
        // Copies are most of a list, and nearly all of them are the same as before.
        let mut known: HashMap<NodeId, &Object> = HashMap::new();
        for o in previous.into_iter().flat_map(|b| &b.instances).filter(|o| o.multimesh.is_some() && o.pass == 0) {
            known.insert(o.id, o);
        }
        let origin = view.origin();
        let mut result = Self { origin, environment: view.environment.clone(), ..Self::default() };
        let mut meshes = HashMap::new();
        let mut materials = HashMap::new();
        let mut material = |m: &Material| {
            *materials.entry((m.key(), m.priority)).or_insert_with(|| {
                result.materials.push(m.clone());
                result.materials.len() - 1
            })
        };
        scene.visit(view.layers, |id, node, pose| {
            if stream.sealed && asleep(node) {
                return;
            }
            let pose = pose.relative(origin);
            let edited = scene.revision(id).unwrap_or_default();
            let known = known.get(&id).filter(|o| o.edited == edited);
            let mut groups = Vec::new();
            let assembly = matches!(node.content, Content::Assembly(_));
            match &node.content {
                Content::Mesh(mesh) => match stream.deferred.get(&id) {
                    Some(None) => return,
                    Some(Some(before)) => groups.push((before, None, None)),
                    None => groups.push((mesh, None, None)),
                },
                Content::MultiMesh(multimesh) => {
                    let items = known.and_then(|o| o.multimesh.clone());
                    groups.push((
                        &multimesh.mesh,
                        Some(items.unwrap_or_else(|| Arc::new(multimesh.active().to_vec()))),
                        None,
                    ))
                }
                Content::Assembly(_) => {
                    for g in assemblies.groups(id) {
                        groups.push((&g.mesh, None, Some(g)));
                    }
                }
                Content::Light(l) => {
                    result.lamps.push(Lamp::new(id, node, pose, l));
                    return;
                }
                _ => return,
            };
            for (mesh, multi, group) in groups {
                let key = *meshes.entry(mesh.key()).or_insert_with(|| {
                    result.meshes.push(mesh.clone());
                    result.meshes.len() - 1
                });
                let b = node.bounds.unwrap_or_else(|| mesh.bounds());
                let mut aabb = [0.; 6];
                aabb[..3].copy_from_slice(&b.position.to_array().map(f64::from));
                aabb[3..].copy_from_slice(&b.size.to_array().map(f64::from));
                if let Some(g) = group
                    && node.bounds.is_none()
                {
                    aabb = g.bounds();
                }
                if let Some(items) = &multi
                    && node.bounds.is_none()
                {
                    aabb = known.map_or_else(|| multimesh_bounds(mesh, items), |o| o.aabb);
                }
                let mut pass = 0;
                let (range, margins) = range(node);
                let rows = OnceLock::new();
                if let Some(old) = known.filter(|o| o.pose == pose).and_then(|o| o.rows.get()) {
                    rows.get_or_init(|| old.clone());
                }
                let mut passes: Vec<_> = (0..mesh.surfaces().len()).map(|i| node.surface_material(mesh, i)).collect();
                loop {
                    let indices = passes.iter().map(|m| m.map(&mut material)).collect();
                    result.instances.push(Object {
                        edited,
                        generation: if let Content::Assembly(a) = &node.content { a.generation } else { 0 },
                        bounds_override: node.bounds,
                        id,
                        assembly,
                        slots: group.map(|g| g.slots.clone()),
                        pass,
                        mesh: key,
                        multimesh: multi.clone(),
                        rows: rows.clone(),
                        changed: vec![],
                        waiting: stream.deferred.contains_key(&id),
                        materials: indices,
                        pose,
                        aabb,
                        layers: node.layers,
                        cast_shadow: node.shadow,
                        plain_normals: node.plain_normals(),
                        sorting_offset: node.sorting_offset,
                        extra_cull_margin: node.extra_cull_margin,
                        lod_bias: node.lod_bias,
                        priority: node.priority,
                        margins,
                        range,
                    });
                    pass += 1;
                    for p in &mut passes {
                        *p = p.and_then(|v| v.next_pass.as_deref());
                    }
                    if passes.iter().all(Option::is_none) {
                        break;
                    }
                }
            }
        });
        result.assemblies = assemblies;
        result.sky = view.environment.sky.as_ref().map(&mut material);
        result.post = view.environment.post().map(material);
        result
    }
}

impl Object {
    /// Around a mesh that has changed since the list was made, or around all its copies.
    pub fn bounds_of(&self, mesh: &Mesh) -> [f64; 6] {
        multimesh_bounds(mesh, self.multimesh.as_ref().map_or(&[], |items| items))
    }
}

impl Batch {
    /// The spotlight with a map of its own: the only lamp with a shadow, which asks for it with
    /// `Spot::shadow` alone.
    pub fn spot(&self) -> Option<(Pose, crate::Light)> {
        let mut all = self.lamps.iter().filter(|l| l.shadow().is_some());
        let first = all.next().filter(|l| l.casts.is_none())?;
        all.next().is_none().then_some((first.pose, first.light))
    }
    /// Whether lamps have their shadows in the atlas.
    pub fn atlas(&self) -> bool {
        self.lamps.iter().any(|l| l.shadow().is_some()) && self.spot().is_none()
    }
    /// Check edits through IndexMut/get_mut before accepting the fast path.
    /// The node transform can change independently of the instance array.
    pub fn moves(&mut self, scene: &Scene, layers: u32, stream: &Stream) -> bool {
        let deferred = &stream.deferred;
        let mut i = 0;
        let mut lamps = 0;
        let mut valid = true;
        scene.visit(layers, |id, node, pose| {
            if !valid {
                return;
            }
            // One that was listed when it fell asleep stays until the next list.
            if stream.sealed && asleep(node) && self.instances.get(i).is_none_or(|s| s.id != id) {
                return;
            }
            let pose = pose.relative(self.origin);
            match &node.content {
                Content::Group => return,
                Content::Light(l) => {
                    if let Some(entry) = self.lamps.get_mut(lamps) {
                        let next = Lamp::new(id, node, pose, l);
                        // One more or one less can move all shadows to the atlas or back.
                        if entry.shadow().is_some() != next.shadow().is_some()
                            || entry.casts.is_some() != next.casts.is_some()
                        {
                            valid = false;
                            return;
                        }
                        *entry = next
                    } else {
                        valid = false
                    }
                    lamps += 1;
                    return;
                }
                Content::Assembly(a) if a.slots().is_empty() => return,
                Content::Mesh(_) if matches!(deferred.get(&id), Some(None)) => return,
                _ => (),
            }
            let begin = i;
            let before = deferred.get(&id).and_then(Option::as_ref);
            while self.instances.get(i).is_some_and(|s| s.id == id) {
                let last = self.instances.get(i + 1).is_none_or(|n| n.id != id || n.pass == 0);
                let src = &mut self.instances[i];
                i += 1;
                src.pose = pose;
                if pose.mirrored() {
                    valid = false;
                    return;
                }
                let edited = scene.revision(id).unwrap_or_default();
                if edited == src.edited && !src.waiting {
                    continue;
                }
                let mesh = &self.meshes[src.mesh];
                (src.range, src.margins) = range(node);
                let same = match &node.content {
                    Content::Mesh(m) => !src.assembly && src.multimesh.is_none() && before.unwrap_or(m).same(mesh),
                    Content::MultiMesh(m) => {
                        let Some(items) = &mut src.multimesh else {
                            valid = false;
                            return;
                        };
                        let active = m.active();
                        if mesh.same(&m.mesh) && items.len() == active.len() {
                            for (offset, after) in active.iter().enumerate() {
                                if items[offset] != *after {
                                    Arc::make_mut(items)[offset] = *after;
                                    if let Some(last) = src.changed.last_mut()
                                        && last.end == offset
                                    {
                                        last.end += 1;
                                    } else {
                                        src.changed.push(offset..offset + 1)
                                    }
                                }
                            }
                            if !src.changed.is_empty() {
                                src.rows = OnceLock::new();
                                if node.bounds.is_none() {
                                    src.aabb = multimesh_bounds(mesh, active);
                                }
                            }
                            true
                        } else {
                            false
                        }
                    }
                    Content::Assembly(a) => src.assembly && a.generation == src.generation,
                    _ => false,
                };
                // The largest of copies that turn or grow is another one in every picture. An assembly has it on the card.
                if !src.assembly {
                    src.lod_bias = node.lod_bias;
                }
                if !same
                    || src.bounds_override != node.bounds
                    || src.layers != node.layers
                    || src.priority != node.priority
                    || src.cast_shadow != node.shadow
                    || src.plain_normals != node.plain_normals()
                    || src.lod_bias != node.lod_bias
                    || src.sorting_offset != node.sorting_offset
                    || src.extra_cull_margin != node.extra_cull_margin
                {
                    valid = false;
                    return;
                }
                for (j, index) in src.materials.iter().enumerate() {
                    let mut mat = node.surface_material(mesh, j);
                    for _ in 0..src.pass {
                        mat = mat.and_then(|m| m.next_pass.as_deref());
                    }

                    match (index, mat) {
                        (None, None) => (),
                        (Some(index), Some(m))
                            if m.same(&self.materials[*index])
                                && m.priority == self.materials[*index].priority
                                && (!last || m.next_pass.is_none()) => {}
                        _ => {
                            valid = false;
                            return;
                        }
                    }
                }
                src.edited = edited;
                src.waiting = before.is_some();
            }
            if begin == i {
                valid = false
            }
        });
        valid && i == self.instances.len() && lamps == self.lamps.len()
    }
}
