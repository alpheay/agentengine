//! Geometry and objects of a dump on the GPU, and which of them each pass draws.
pub(super) mod assembly;
pub mod compact;
mod lamps;
mod stream;
use super::{
    batch::Batch,
    materials::{Attributes, Materials},
    packing, weld,
};
use crate::{Pass, Shadow, pose::*};
use agentengine_core::{Fault, Result, Vec3, jobs};
use agentengine_gpu::{Gpu, wgpu::*};
use bytemuck::{Pod, Zeroable};
use std::cmp::Reverse;
use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, Weak},
};
pub(super) use stream::Stream;
pub use stream::Warmup;

/// The structs of `shaders/include/frame.wgsl` in `agentengine-gpu`.
#[derive(Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct Frame {
    pub view: [[f32; 4]; 4],
    pub inv_view: [[f32; 4]; 4],
    pub projection: [[f32; 4]; 4],
    pub inv_projection: [[f32; 4]; 4],
    pub clip: [[f32; 4]; 4],
    pub shadow_near: [[f32; 4]; 4],
    pub shadow_far: [[f32; 4]; 4],
    pub camera: [f32; 3],
    pub time: f32,
    pub viewport: [f32; 2],
    pub pixel: [f32; 2],
    pub ambient: [f32; 3],
    pub reflection: f32,
    pub fog_color: [f32; 3],
    pub fog_density: f32,
    pub fog_begin: f32,
    pub fog_end: f32,
    pub fog_curve: f32,
    pub sun_scatter: f32,
    pub sun: [f32; 3],
    pub sun_specular: f32,
    pub sun_color: [f32; 3],
    pub shadow_opacity: f32,
    pub fill: [f32; 3],
    pub fill_specular: f32,
    pub fill_color: [f32; 3],
    pub fog: f32,
    pub shadow_split: [f32; 2],
    pub shadow_fade: [f32; 2],
    pub shadow_normal_bias: [f32; 2],
    pub shadow_pixel: f32,
    pub shadow_bias: f32,
    pub spot_clip: [[f32; 4]; 4],
    pub origin: [f32; 3],
    /// Only for `passes.rs`.
    pub shown: u32,
    /// Columns, rows and slices of the grid of lamps, all 0 without one.
    pub lamp_grid: [u32; 4],
    /// `Grid::depth`, then one over the width of the atlas.
    pub lamp_depth: [f32; 4],
    pub fog_east: [f32; 4],
    pub fog_south: [f32; 4],
    pub ambient_along: [[f32; 4]; 3],
    pub exposure: f32,
    pub tone: u32,
    /// Bit 0: smoke is in the map of the sun. Bit 1: in that of the single spotlight.
    pub smoke: u32,
    pub rest: f32,
    pub bloom: [f32; 3],
    pub last: f32,
    pub air: super::air::Numbers,
}

#[derive(Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct Light {
    pub position: [f32; 3],
    pub inv_radius: f32,
    pub color: [f32; 3],
    pub attenuation: f32,
    pub direction: [f32; 3],
    pub specular: f32,
    pub cone: f32,
    pub cone_attenuation: f32,
    /// 1 for the spotlight with a map of its own.
    pub casts_shadow: f32,
    pub layers: u32,
}

#[derive(Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct Draw {
    model: [[f32; 4]; 3],
    lights: u32,
    first_instance: u32,
    mode: u32,
    layers: u32,
}

#[derive(Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
struct Instance {
    model: [[f32; 4]; 3],
    color: [u32; 2],
    custom: [u32; 2],
    draw: u32,
    pad: [u32; 3],
}

/// Keep stationary copies composed in f64. Moving nodes keep their local rows
/// across rebuilds so that a new draw list does not restart their first move.
pub struct Rows {
    pose: Pose,
    data: Vec<Instance>,
}
impl Rows {
    fn new(pose: Pose, items: &[crate::Instance]) -> Self {
        Self { pose, data: copies(pose, items).collect() }
    }
}

/// 1.0 in every half float.
const WHITE: [u32; 2] = [0x3c00_3c00; 2];

/// Where a list of triangles lies in the index buffer.
#[derive(Clone, Default)]
struct Triangles {
    look: Range<u32>,
    /// The same triangles for shadows. These need positions only, so vertices
    /// that differ in nothing else count as one.
    shape: Range<u32>,
}
#[derive(Clone)]
struct Lod {
    edge_length: f64,
    triangles: Triangles,
}
#[derive(Default)]
pub(super) struct Pages {
    surfaces: HashMap<(usize, usize, bool), Weak<Part>>,
    pending: HashMap<usize, stream::Pending>,
    /// How many draw lists have asked for meshes.
    lists: u64,
    pub compute: Option<agentengine_gpu::Pipelines>,
    pub skins: super::skin::Skins,
}
impl Pages {
    /// Let go of the meshes that workers still prepare. Whoever needs one asks for it again.
    pub fn forget(&mut self) {
        self.pending.clear();
    }
    #[cfg(test)]
    pub fn preparing(&self) -> usize {
        self.pending.len()
    }
    pub fn bytes(&self) -> u64 {
        let parts = self.surfaces.values().filter_map(Weak::upgrade).filter(|p| p.figure.is_none());
        parts.map(|p| p.geometry.size()).sum::<u64>() + self.skins.bytes()
    }
}
pub(super) struct Part {
    pub geometry: Buffer,
    pub attributes: u64,
    pub indices: u64,
    pub base_vertex: i32,
    triangles: Triangles,
    lods: Vec<Lod>,
    /// Its place among the figures that share the buffer.
    pub figure: Option<super::skin::Place>,
}
impl Part {
    /// The same triangles for vertices in another buffer.
    pub fn at(&self, geometry: Buffer, [attributes, indices]: [u64; 2], figure: super::skin::Place) -> Self {
        let (triangles, lods) = (self.triangles.clone(), self.lods.clone());
        let base_vertex = figure.first_vertex() as i32;
        Self { geometry, attributes, indices, base_vertex, triangles, lods, figure: Some(figure) }
    }
}

/// One surface of one object.
pub struct Item {
    node: usize,
    part: usize,
    first_instance: u32,
    /// A non-identity parent was baked into the initial upload. Undo it on first motion.
    pub(super) baked: bool,
    bank: usize,
    commands: Range<u32>,
    instances: u32,
    /// Index into `Materials::kinds` and `Materials::groups`, then `Bound::row`. None for
    /// surfaces that only cast shadows.
    pub look: Option<(usize, usize, Option<u32>)>,
    priority: i32,
    /// The place among blended objects at the same distance. In one mesh Godot draws the
    /// last surface first, and the next pass of a material before the material itself.
    order: (usize, Reverse<usize>, Reverse<usize>),
}
struct Node {
    id: crate::NodeId,
    in_range: bool,
    margins: [f64; 2],
    followup: bool,
    pose: Pose,
    plain_normals: bool,
    moved: bool,
    bounds: Bounds,
    /// Its own, times `lod_bias`.
    scale: f64,
    lod_bias: f64,
    layers: u32,
    cast_shadow: Shadow,
    sorting_offset: f64,
    range: [f64; 2],
    /// Its entries in `World::items`.
    items: Range<usize>,
    /// Has a surface that casts a shadow, and whether a shader moves that with the time.
    solid: bool,
    waves: bool,
    /// Whether the shadow maps of the lamps show it, and `lamps::key`.
    cast: bool,
    key: u64,
}

/// One draw call.
#[derive(Clone)]
pub struct Call {
    pub page: usize,
    pub kind: usize,
    pub group: usize,
    pub row: Option<u32>,
    /// Only the sun and the fill light reach it.
    pub plain: bool,
    pub indices: Range<u32>,
    pub base_vertex: i32,
    pub instances: Range<u32>,
    /// For the shadow pass: the material moves the vertices.
    pub own: bool,
    pub shadow_cull: usize,
    pub bank: usize,
    pub commands: Range<u32>,
    /// Priority and distance of something transparent.
    pub sort: (i32, f64),
}

/// All draw calls of one frame.
#[derive(Default)]
pub struct Plan {
    pub shadow: [Vec<Call>; 3],
    pub opaque: Vec<Call>,
    pub transparent: Vec<Call>,
    /// Triangles of transparent surfaces within reach of the sun's shadow maps. They cast no
    /// shadow in either engine, but Godot adds them to its count before it leaves them out.
    pub clear: u64,
}
/// Triangles, with every instance counted.
pub fn triangles(calls: &[Call]) -> u64 {
    calls.iter().filter(|c| c.commands.is_empty()).map(|c| c.indices.len() as u64 / 3 * c.instances.len() as u64).sum()
}

struct Lamp {
    pose: Pose,
    bounds: Bounds,
    mask: u32,
    spot: bool,
    range: f64,
    /// Sine and cosine of half the angle.
    cone: Option<(f64, f64)>,
    data: Light,
}

pub struct World {
    pub compact: Vec<compact::Compact>,
    motion: Option<compact::Motion>,

    /// Empties a shadow map of a lamp.
    pub clear: RenderPipeline,
    pub instances: Buffer,
    pub table: Buffer,
    pub items: Vec<Item>,
    nodes: Vec<Node>,
    parts: Vec<Arc<Part>>,
    lamps: Vec<Lamp>,
    /// The lamps of this picture, in the order of the scene.
    lit: Vec<usize>,
    draws: Vec<Draw>,
    masks: [u32; 2],
    /// Nodes that show a figure, each with the pose that its bounds and the shadow maps know.
    figures: Vec<(usize, u64)>,
    /// How much of the light of each of `lit` this picture has. Empty if it has all.
    strength: Vec<f32>,
    /// The lamps are sorted into cells, so they are no longer chosen per object.
    grid: bool,
    /// Whether lamps have maps in the atlas, so that somebody asks for `disturbed`.
    tracks: bool,
    /// Where something that casts a shadow has changed since the maps were drawn.
    disturbed: Vec<Bounds>,
    time: Option<f32>,
    /// `Scene::again`.
    pub again: Vec<(crate::NodeId, i32)>,
}

/// As many lamps as one picture can have.
pub const LAMPS: usize = 32;

/// The camera of one frame.
pub struct View {
    pub pose: Pose,
    pub near: f64,
    pub far: f64,
    /// Half extents of the image at distance 1.
    pub width: f64,
    pub height: f64,
    /// Its middle there. Not zero for a part of a larger picture.
    pub shift: [f64; 2],
    pub parallel: bool,
    pub shadow_anchor: V3,
}
impl View {
    pub fn new(camera: &crate::View, size: [u32; 2]) -> Self {
        let aspect = f64::from(size[0]) / f64::from(size[1]);
        let (width, height, parallel, shift) = camera.projection.shape(aspect);
        Self {
            pose: camera.camera,
            near: camera.near,
            far: camera.far,
            width,
            height,
            shift,
            parallel,
            shadow_anchor: camera.shadow_anchor,
        }
    }
    pub fn frustum(&self, near: f64, far: f64) -> Frustum {
        Frustum::new(&self.pose, self.width, self.height, self.shift, near, far, self.parallel)
    }
}

pub(super) struct Loaded {
    pub positions: Vec<[f32; 3]>,
    pub rest: Vec<Attributes>,
    /// Which vertices of the surface these are.
    pub kept: Vec<u32>,
    /// The full surface, then its simpler versions.
    indices: Vec<(f64, Vec<u32>)>,
    /// The same with one vertex per position.
    shapes: Vec<Vec<u32>>,
}
/// `sorted` surfaces blend, so their triangles stay in order.
fn load(surface: &crate::Surface, sorted: bool) -> Result<Loaded> {
    load_apart(surface, sorted, &[])
}
/// Vertices with different numbers in `apart` are never taken as one.
pub(super) fn load_apart(surface: &crate::Surface, sorted: bool, apart: &[u32]) -> Result<Loaded> {
    if surface.primitive != crate::Primitive::Triangles {
        return Err(Fault::new("Expected triangles"));
    }
    let n = surface.positions.len();
    let mut positions: Vec<_> = surface.positions.iter().map(|v| v.to_array()).collect();
    let normals = &surface.normals;
    let tangents = &surface.tangents;
    let colors = &surface.colors;
    let uv = &surface.uv;
    let uv2 = &surface.uv2;
    let mut rest: Vec<_> = (0..n)
        .map(|i| {
            let [x, y, z, side] = tangents.get(i).map_or([1.0, 0.0, 0.0, 1.0], |v| v.to_array());
            Attributes {
                normal: packing::normal(normals.get(i).copied().unwrap_or(Vec3::BACK)),
                tangent: packing::tangent(Vec3::new(x, y, z), side),
                color: colors.get(i).map_or([255; 4], |&c| packing::color(c)),
                uv: uv.get(i).map(|v| v.to_array()).unwrap_or_default(),
                uv2: uv2.get(i).map(|v| v.to_array()).unwrap_or_default(),
            }
        })
        .collect();
    let base = if surface.indices.is_empty() { (0..n as u32).collect() } else { surface.indices.clone() };
    let mut indices = vec![(0., base)];
    indices.extend(surface.lods.iter().map(|l| (1. / f64::from(l.pixels), l.indices.clone())));
    for (_, list) in &mut indices {
        // OpenGL takes flat values from a triangle's last vertex, WebGPU from its first.
        list.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.rotate_right(1));
    }
    let place = |i: usize| positions[i].map(f32::to_bits);
    let same = weld::same(n, |i| (place(i), bytemuck::cast::<_, [u32; 7]>(rest[i]), apart.get(i)));
    for (_, list) in &mut indices {
        list.iter_mut().for_each(|i| *i = same[*i as usize]);
        if !sorted {
            *list = weld::order(list, n);
        }
    }
    let kept = weld::renumber(n, indices.iter_mut().map(|(_, list)| list));
    positions = kept.iter().map(|i| positions[*i as usize]).collect();
    rest = kept.iter().map(|i| rest[*i as usize]).collect();
    let same = weld::same(kept.len(), |i| (positions[i].map(f32::to_bits), apart.get(kept[i] as usize)));
    let shape = |list: &Vec<u32>| {
        let list: Vec<_> = list.iter().map(|i| same[*i as usize]).collect();
        weld::order(&list, kept.len())
    };
    let shapes = indices.iter().map(|(_, list)| shape(list)).collect();
    Ok(Loaded { positions, rest, kept, indices, shapes })
}

pub fn linear(c: [f32; 4], energy: f32) -> [f32; 3] {
    std::array::from_fn(|i| {
        let v = c[i];
        let l = if v < 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        l * energy
    })
}

fn lamp(&super::batch::Lamp { pose, layers: mask, light: l, .. }: &super::batch::Lamp) -> Lamp {
    let pose = pose.orthonormal();
    let spot = l.spot.is_some();
    let (range, attenuation) = (l.range, l.attenuation);
    let angle = f64::from(l.spot.map_or(0., |s| s.angle)).to_radians();
    let side = if spot { agentengine_core::real::tan(angle) * range } else { range };
    let reach = if spot {
        [-side, -side, -range, 2.0 * side, 2.0 * side, range]
    } else {
        [-side, -side, -side, 2.0 * side, 2.0 * side, 2.0 * side]
    };
    Lamp {
        bounds: Bounds::new(&pose, &reach, 0.0),
        pose,
        mask,
        spot,
        range,
        cone: spot.then(|| (agentengine_core::real::sin(angle), agentengine_core::real::cos(angle))),
        data: Light {
            inv_radius: 1.0 / range as f32,
            color: linear(l.color.to_array(), l.energy * std::f32::consts::PI),
            attenuation,
            specular: l.specular * 2.0,
            cone: if spot { agentengine_core::real::cos(angle) as f32 } else { -2.0 },
            cone_attenuation: l.spot.map_or(0., |s| 1. / s.attenuation),
            casts_shadow: if l.spot.is_some_and(|s| s.shadow) { 1. } else { 0. },
            layers: mask,
            ..Default::default()
        },
    }
}

fn upload_part(device: &Device, part: Loaded) -> Result<Arc<Part>> {
    upload_for(device, part, BufferUsages::VERTEX | BufferUsages::INDEX).map(Arc::new)
}
pub(super) fn upload_for(device: &Device, part: Loaded, usage: BufferUsages) -> Result<Part> {
    let count: usize = part.indices.iter().map(|(_, list)| list.len()).sum();
    let mut indices = Vec::<u32>::with_capacity(count * 2);
    let mut add = |list: Vec<u32>| {
        let start = indices.len() as u32;
        indices.extend(list);
        start..indices.len() as u32
    };
    let lists = part.indices.into_iter().zip(part.shapes);
    let mut ranges = lists.map(|((edge_length, look), shape)| Lod {
        edge_length,
        triangles: Triangles { look: add(look), shape: add(shape) },
    });
    let full = ranges.next().map_or_else(Default::default, |l| l.triangles);
    let lods = ranges.collect();
    // All three slices have the same lifetime and four-byte alignment.
    // Write directly to the final mapping, including on a mesh worker.
    let positions = bytemuck::cast_slice(&part.positions);
    let attributes = bytemuck::cast_slice(&part.rest);
    let indices = bytemuck::cast_slice(&indices);
    let a = positions.len();
    let b = a + attributes.len();
    let size = (b + indices.len()) as u64;
    if size > device.limits().max_buffer_size {
        return Err(Fault::new("Mesh exceeds device buffer limit"));
    }
    let geometry =
        device.create_buffer(&BufferDescriptor { label: Some("mesh"), size, usage, mapped_at_creation: true });
    {
        let mut data = geometry.get_mapped_range_mut(..).map_err(|e| Fault::new(e.to_string()))?;
        data.slice(..a).copy_from_slice(positions);
        data.slice(a..b).copy_from_slice(attributes);
        data.slice(b..).copy_from_slice(indices);
    }
    geometry.unmap();
    let (attributes, indices) = (a as u64, b as u64);
    Ok(Part { base_vertex: 0, triangles: full, lods, geometry, attributes, indices, figure: None })
}

fn masks(e: &crate::Environment) -> [u32; 2] {
    [e.sun, e.fill].map(|l| l.map_or(u32::MAX, |d| d.layers))
}
impl World {
    pub fn new(
        gpu: &Gpu,
        scene: &Batch,
        materials: &Materials,
        pages: &mut Pages,
        previous: Option<&World>,
        layouts: &super::Layouts,
    ) -> Result<Self> {
        let mut first_part = Vec::new();
        let mut jobs = Vec::new();
        for mesh in &scene.meshes {
            first_part.push(jobs.len());
            jobs.extend(mesh.surfaces().iter().enumerate().map(|(i, s)| (s, (mesh.key(), i, false), mesh)));
        }
        let surface = |source: &super::batch::Object, s: usize| {
            let last = scene.meshes[source.mesh].surfaces().len().saturating_sub(1);
            first_part[source.mesh] + s.min(last)
        };
        for source in &scene.instances {
            for (s, material) in source.materials.iter().enumerate() {
                let bound = material.and_then(|m| materials.bound[m].as_ref());
                if bound.is_some_and(|b| materials.kinds[b.kind].state.pass == Pass::Transparent) {
                    jobs[surface(source, s)].1.2 = true;
                }
            }
        }
        // Immutable surfaces are shared across changes of topology and
        // cameras. A weak cache never pins tiles after their last view.
        pages.surfaces.retain(|_, p| p.strong_count() != 0);
        let resident = |key: &(usize, usize, bool)| {
            let find = |key| pages.surfaces.get(&key).and_then(Weak::upgrade);
            find(*key).or_else(|| find((key.0, key.1, true)))
        };
        let mut parts: Vec<Option<Arc<Part>>> = jobs.iter().map(|(_, key, _)| resident(key)).collect();
        // Only new surfaces are worth the way to the workers and back.
        let fresh: Vec<_> = (0..jobs.len()).filter(|&i| parts[i].is_none()).collect();
        pages.skins.prepare(gpu)?;
        let made = jobs::map(&fresh, |&i| {
            let (surface, key, mesh) = &jobs[i];
            if mesh.bent().is_some() {
                return pages.skins.add(gpu, mesh, key.1, key.2).map(Arc::new);
            }
            upload_part(&gpu.device, load(surface, key.2)?)
        });
        for (i, part) in fresh.into_iter().zip(made) {
            let part = part?;
            pages.surfaces.insert(jobs[i].1, Arc::downgrade(&part));
            parts[i] = Some(part);
        }
        let parts: Vec<_> = parts.into_iter().flatten().collect();

        let (mut nodes, mut items, mut draws) = (Vec::new(), Vec::new(), Vec::new());
        let visible: std::collections::HashSet<_> = previous
            .into_iter()
            .flat_map(|w| &w.nodes)
            .filter(|n| n.in_range && n.margins != [0.; 2])
            .map(|n| n.id)
            .collect();
        let moving: std::collections::HashSet<_> =
            previous.into_iter().flat_map(|w| &w.nodes).filter(|n| n.moved).map(|n| n.id).collect();
        let mut builders: Vec<(crate::NodeId, compact::Builder)> = vec![];
        // Direct draws occupy a prefix. Compute writes compacted assembly instances
        // to the remaining space, so the CPU never creates a zeroed ship-sized copy.
        let mut output = scene
            .instances
            .iter()
            .filter(|s| !s.assembly)
            .map(|s| {
                s.multimesh.as_ref().map_or(1, |m| m.len())
                    * s.materials.iter().filter(|m| s.pass == 0 || m.is_some()).count()
            })
            .sum::<usize>();
        let mut local = Vec::with_capacity(output);
        let tracks = scene.atlas();
        let views = 3 + usize::from(scene.spot().is_some() || tracks);
        let mut mesh = 0;
        for source in &scene.instances {
            // The passes of one mesh follow each other.
            mesh += usize::from(source.pass == 0);
            let pose = source.pose;
            // All surfaces of an assembly are contiguous in the scene walk.
            let bank = if source.assembly {
                if builders.last().is_none_or(|(id, _)| *id != source.id) {
                    builders.push((source.id, compact::Builder::default()));
                }
                let mesh = &scene.meshes[source.mesh];
                let start = first_part[source.mesh];
                scene.assemblies.retain_geometry(source.id, mesh, &parts[start..start + mesh.surfaces().len()]);
                builders.len() - 1
            } else {
                0
            };
            let single =
                [Instance { model: Pose::default().rows(), color: WHITE, custom: [0; 2], ..Default::default() }];
            let moved = !source.assembly && (source.multimesh.is_none() || moving.contains(&source.id));
            let mut fresh = None;
            let copies: &[Instance] = match &source.multimesh {
                _ if source.assembly => &[],
                None => &single,
                Some(m) => {
                    let pose = if moved { Pose::default() } else { pose };
                    let mut rows = source.rows.get_or_init(|| Arc::new(Rows::new(pose, m)));
                    // The node has moved since.
                    if rows.pose != pose {
                        rows = fresh.insert(Arc::new(Rows::new(pose, m)));
                    }
                    &rows.data
                }
            };
            let first_item = items.len();
            for (s, material) in source.materials.iter().enumerate() {
                if source.pass > 0 && material.is_none() {
                    continue;
                }
                let draw = draws.len() as u32;
                let bound = material.and_then(|m| materials.bound[m].as_ref());
                let first_instance = if source.assembly { output } else { local.len() } as u32;
                local.extend(copies.iter().enumerate().map(|(i, item)| Instance {
                    draw,
                    pad: [first_instance + i as u32, 0, 0],
                    ..*item
                }));
                let commands = if let Some(slots) = &source.slots {
                    output += views * slots.len();
                    builders[bank].1.add(
                        &parts[surface(source, s)],
                        slots,
                        first_instance,
                        bound.is_some_and(|b| materials.shadow[b.kind].is_some()),
                        draw,
                        source.extra_cull_margin as f32,
                        source.lod_bias as f32,
                    )?
                } else {
                    0..0
                };
                items.push(Item {
                    bank,
                    commands,
                    node: nodes.len(),
                    part: surface(source, s),
                    first_instance,
                    baked: !moved && source.multimesh.is_some() && pose != Pose::default(),
                    instances: source.slots.as_ref().map_or(copies.len(), |s| s.len()) as u32,
                    look: bound.map(|b| (b.kind, b.group, b.row)),
                    priority: source.priority.saturating_add(material.map_or(0, |m| scene.materials[m].priority)),
                    order: (mesh, Reverse(s), Reverse(source.pass)),
                });
                draws.push(Draw { model: pose.rows(), first_instance, ..Default::default() });
            }

            let looks = || items[first_item..].iter().map(|i: &Item| i.look.map(|l| &materials.kinds[l.0]));
            nodes.push(Node {
                solid: source.pass == 0
                    && source.cast_shadow != Shadow::Off
                    && looks().any(|k| k.is_none_or(|k| k.state.pass != Pass::Transparent)),
                waves: looks().flatten().any(|k| k.waves),
                cast: false,
                key: if tracks { lamps::key(source, &scene.meshes[source.mesh], scene, materials) } else { 0 },
                items: first_item..items.len(),
                id: source.id,
                in_range: visible.contains(&source.id),
                margins: source.margins,
                followup: source.pass != 0,
                plain_normals: source.plain_normals,
                moved,
                bounds: Bounds::new(&pose, &source.aabb, source.extra_cull_margin),
                scale: pose.largest_scale() * source.lod_bias,
                lod_bias: source.lod_bias,
                pose,
                layers: source.layers,
                cast_shadow: source.cast_shadow,
                sorting_offset: source.sorting_offset,
                range: source.range,
            });
        }
        // A player would rather see one thing inside out than lose the game.
        if cfg!(debug_assertions)
            && let Some(i) = nodes.iter().position(|n| n.pose.mirrored())
        {
            return Err(Fault::new("Mirrored objects need pipelines with the other winding")
                .at(format!("{:?}", scene.instances[i].id), 0)
                .fix("Give the node a scale above 0 on every axis, and mirror the vertices of its mesh instead"));
        }

        let buffer = |label, contents: &[u8], usage| agentengine_gpu::initialized(gpu, label, contents, usage);
        let bends = |(i, o): (usize, &super::batch::Object)| Some((i, scene.meshes[o.mesh].bent()?.now().revision));
        let figures = scene.instances.iter().enumerate().filter_map(bends).collect();
        let bytes = output.max(1) as u64 * size_of::<Instance>() as u64;
        let max = gpu.device.limits().max_storage_buffer_binding_size;
        if bytes > max {
            return Err(Fault::new("Scene instances exceed device capacity"));
        }
        let out = previous
            .map(|w| &w.instances)
            .filter(|b| b.size() >= bytes && b.size() / 4 <= bytes)
            .cloned()
            .unwrap_or_else(|| {
                gpu.device.create_buffer(&BufferDescriptor {
                    label: Some("instances"),
                    size: bytes.next_power_of_two().min(max),
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            });
        let instances = out;
        let table = buffer("draws", bytemuck::cast_slice(&draws), BufferUsages::STORAGE | BufferUsages::COPY_DST)?;
        let motion = compact::Motion::new(gpu, &mut pages.compute, &local, &instances, &table, layouts)?;
        let clear = pages.compute.as_ref().expect("loaded").get("clear lamp")?;
        let agentengine_gpu::Pipeline::Render(clear) = clear else { unreachable!() };
        Ok(Self {
            clear: clear.clone(),
            motion,
            compact: builders
                .into_iter()
                .map(|(id, builder)| {
                    builder.finish(
                        gpu,
                        id,
                        scene.assemblies.buffers(id),
                        previous.and_then(|w| w.compact.iter().find(|old| old.id == id)),
                        &instances,
                        &table,
                        &pages.compute,
                        layouts,
                    )
                })
                .collect::<Result<_>>()?,
            table,
            instances,
            items,
            nodes,
            parts,
            masks: masks(&scene.environment),
            lamps: scene.lamps.iter().map(lamp).collect(),
            lit: (0..scene.lamps.len().min(LAMPS)).collect(),
            draws,
            figures,
            strength: vec![],
            grid: false,
            tracks,
            disturbed: vec![],
            time: None,
            again: Vec::new(),
        })
    }

    /// Figures move within their node, so their bounds are new in each picture, and so are the shadow maps
    /// that show them.
    pub fn follow(&mut self, gpu: &Gpu, batch: &Batch) {
        let mut moved = false;
        for (i, known) in &mut self.figures {
            let (n, src) = (&mut self.nodes[*i], &batch.instances[*i]);
            let mesh = &batch.meshes[src.mesh];
            let Some(revision) = mesh.bent().map(|bent| bent.now().revision) else { continue };
            // An assembly culls its parts by itself, and other nodes can have a box that somebody chose.
            let fixed = src.assembly || src.bounds_override.is_some();
            let bounds =
                if fixed { n.bounds } else { Bounds::new(&n.pose, &src.bounds_of(mesh), src.extra_cull_margin) };
            let apart = (bounds.min, bounds.max) != (n.bounds.min, n.bounds.max);
            let before = std::mem::replace(&mut n.bounds, bounds);
            if n.cast && (apart || *known != revision) {
                self.disturbed.extend(before.and(bounds));
            }
            *known = revision;
            moved |= apart;
        }
        if moved && !self.lamps.is_empty() {
            self.draws();
            gpu.queue.write_buffer(&self.table, 0, bytemuck::cast_slice(&self.draws));
        }
    }

    /// Bend the figures that one of the passes shows. `lamps` has the calls of each shadow map.
    pub fn bend(&self, gpu: &Gpu, graph: &mut agentengine_gpu::Graph, plan: &Plan, lamps: &[Vec<Call>]) -> Result<()> {
        let shadows = plan.shadow.iter().chain(lamps).flatten();
        let calls = plan.opaque.iter().chain(&plan.transparent).chain(shadows);
        let places = calls.filter_map(|call| self.parts[call.page].figure.as_ref());
        super::skin::bend(gpu, graph, places.collect())
    }

    pub fn bind(&self, pass: &mut RenderPass, page: usize) {
        let part = &self.parts[page];
        pass.set_vertex_buffer(0, part.geometry.slice(..part.attributes));
        pass.set_vertex_buffer(1, part.geometry.slice(part.attributes..part.indices));
        pass.set_index_buffer(part.geometry.slice(part.indices..), IndexFormat::Uint32);
    }
    pub fn moved(&mut self, gpu: &Gpu, batch: &Batch) {
        for (n, src) in self.nodes.iter_mut().zip(&batch.instances) {
            if n.range != src.range || n.margins != src.margins {
                n.in_range &= n.margins != [0.; 2];
                (n.range, n.margins) = (src.range, src.margins);
            }
            let moves = n.pose != src.pose || !src.changed.is_empty();
            if moves || n.lod_bias != src.lod_bias {
                (n.pose, n.lod_bias) = (src.pose, src.lod_bias);
                n.moved |= moves;
                let before = std::mem::replace(&mut n.bounds, Bounds::new(&n.pose, &src.aabb, src.extra_cull_margin));
                if n.cast {
                    self.disturbed.extend(before.and(n.bounds));
                }
                n.scale = n.pose.largest_scale() * src.lod_bias;
            }
        }
        if let Some(motion) = &self.motion {
            let mut rows = Vec::new();
            let mut start = 0;
            let flush = |start: u32, rows: &mut Vec<Instance>| {
                if !rows.is_empty() {
                    gpu.queue.write_buffer(
                        &motion.source,
                        u64::from(start) * size_of::<Instance>() as u64,
                        bytemuck::cast_slice(rows),
                    );
                    rows.clear();
                }
            };
            for (draw, item) in self.items.iter_mut().enumerate() {
                let src = &batch.instances[item.node];
                let Some(m) = src.multimesh.as_ref().filter(|_| self.nodes[item.node].moved) else { continue };
                // First motion replaces baked transforms. Later edits touch
                // only their rows. Adjacent nodes share one queue write.
                let all = 0..m.len();
                let runs = if std::mem::take(&mut item.baked) { std::slice::from_ref(&all) } else { &src.changed[..] };
                for run in runs.iter().filter(|r| !r.is_empty()) {
                    let at = item.first_instance + run.start as u32;
                    if start + rows.len() as u32 != at {
                        flush(start, &mut rows);
                        start = at;
                    }
                    rows.extend(copies(Pose::default(), &m[run.clone()]).enumerate().map(|(i, row)| Instance {
                        draw: draw as u32,
                        pad: [at + i as u32, 0, 0],
                        ..row
                    }));
                }
            }
            flush(start, &mut rows);
        }
        for (lamp_data, src) in self.lamps.iter_mut().zip(&batch.lamps) {
            *lamp_data = lamp(src)
        }
        self.draws();
        if !self.draws.is_empty() {
            gpu.queue.write_buffer(&self.table, 0, bytemuck::cast_slice(&self.draws));
        }
    }
    pub fn motion(&self, graph: &mut agentengine_gpu::Graph) {
        if let Some(motion) = &self.motion {
            motion.record(graph)
        }
    }

    /// The lamps as this view sees them.
    pub fn lights(&self, view: &Pose) -> Vec<Light> {
        let v3 = |v: V3| v.map(|x| x as f32);
        self.lit()
            .map(|(i, strength)| (&self.lamps[i], strength))
            .map(|(l, strength)| Light {
                position: v3(view.apply(l.pose.origin)),
                direction: v3(view.turn(scale(l.pose.axes[2], -1.0))),
                color: if self.strength.is_empty() { l.data.color } else { l.data.color.map(|c| c * strength) },
                // The lamps with a map in the atlas have it from `lamp_maps`.
                casts_shadow: if self.tracks { 0. } else { l.data.casts_shadow },
                ..l.data
            })
            .collect()
    }

    /// Choose the lamps of this picture. Of more than it can have, those stay that reach
    /// into it, spotlights first and then the nearest.
    pub fn choose(&mut self, gpu: &Gpu, view: &View) {
        if std::mem::take(&mut self.grid) {
            // Back from a picture that had more of them.
            self.strength.clear();
            self.lit = (0..self.lamps.len().min(LAMPS)).collect();
            self.draws();
            if !self.draws.is_empty() {
                gpu.queue.write_buffer(&self.table, 0, bytemuck::cast_slice(&self.draws));
            }
        }
        if self.lamps.len() <= LAMPS {
            return;
        }
        let planes = view.frustum(view.near, view.far).planes;
        let far = |i: usize| length(sub(self.lamps[i].pose.origin, view.pose.origin));
        let mut next: Vec<usize> = (0..self.lamps.len()).filter(|&i| self.lamps[i].bounds.inside(&planes)).collect();
        if next.len() > LAMPS {
            next.sort_by(|&a, &b| self.lamps[b].spot.cmp(&self.lamps[a].spot).then_with(|| far(a).total_cmp(&far(b))));
            next.truncate(LAMPS);
            next.sort_unstable();
        }
        if self.lit != next {
            self.lit = next;
            self.draws();
            if !self.draws.is_empty() {
                gpu.queue.write_buffer(&self.table, 0, bytemuck::cast_slice(&self.draws));
            }
        }
    }

    pub fn directional(&mut self, gpu: &Gpu, env: &crate::Environment) {
        let next = masks(env);
        if self.masks != next && !self.draws.is_empty() {
            self.masks = next;
            self.draws();
            gpu.queue.write_buffer(&self.table, 0, bytemuck::cast_slice(&self.draws));
        }
    }
    /// The table of objects, with the lamps that reach each of them.
    pub fn draws(&mut self) -> &[Draw] {
        for (draw, item) in self.draws.iter_mut().zip(&self.items) {
            let node = &self.nodes[item.node];
            let mut left = [8, 8];
            draw.mode = u32::from(node.moved)
                | (u32::from(node.layers & self.masks[0] == 0) << 1)
                | (u32::from(node.layers & self.masks[1] == 0) << 2)
                | (u32::from(node.plain_normals) << 3);
            draw.model = node.pose.rows();
            draw.layers = node.layers;
            draw.lights = 0;
            // With a grid only shaders with an older loop of their own look at these bits.
            for (i, lamp) in self.lit.iter().take(LAMPS).map(|&i| &self.lamps[i]).enumerate() {
                let left = &mut left[usize::from(lamp.spot)];
                if *left > 0 && lamp.mask & node.layers != 0 && lamp.bounds.touches(&node.bounds) {
                    *left -= 1;
                    draw.lights |= 1 << i;
                }
            }
        }
        &self.draws
    }

    /// The lamps that reach a box, up to 8 of each kind as in `draws`. With a grid the shaders have a better list.
    pub fn reaching(&self, bounds: &Bounds) -> u32 {
        let mut left = [8, 8];
        self.lit.iter().take(LAMPS).map(|&i| &self.lamps[i]).enumerate().fold(0, |mask, (i, lamp)| {
            let left = &mut left[usize::from(lamp.spot)];
            let reaches = *left > 0 && lamp.bounds.touches(bounds);
            *left -= i32::from(reaches);
            mask | u32::from(reaches) << i
        })
    }

    /// Decide what to draw, after `range`. `casters` bounds the space of each shadow map.
    pub fn plan(&self, materials: &Materials, view: &View, casters: &[Vec<Plane>; 3], width: u32) -> Plan {
        let frustum = view.frustum(view.near, view.far);
        let eye = view.pose.origin;
        let mut plan = Plan::default();
        let mut transparent: Vec<(i32, f64, &Item, Call)> = Vec::new();
        // Which passes see a node: the camera, then the two shadow maps.
        let seen: Vec<[bool; 4]> = self
            .nodes
            .iter()
            .map(|n| {
                if n.range != [0., f64::INFINITY] && !n.in_range {
                    return [false; 4];
                }
                let casts = !n.followup && n.cast_shadow != Shadow::Off;
                let sun = casts && self.masks[0] & n.layers != 0;
                [
                    n.cast_shadow != Shadow::Only && n.bounds.inside(&frustum.planes),
                    sun && !casters[0].is_empty() && n.bounds.inside(&casters[0]),
                    sun && !casters[1].is_empty() && n.bounds.inside(&casters[1]),
                    casts && !casters[2].is_empty() && n.bounds.inside(&casters[2]),
                ]
            })
            .collect();
        for (item, draw) in self.items.iter().zip(&self.draws) {
            let seen = seen[item.node];
            if seen == [false; 4] {
                continue;
            }
            let node = &self.nodes[item.node];
            let part = &self.parts[item.part];
            let mut triangles = &part.triangles;
            if !part.lods.is_empty() {
                // The coarsest version whose error stays below one pixel.
                let size =
                    (if view.parallel { 1. } else { node.bounds.distance(eye) }) * 2.0 * view.width / f64::from(width);
                for lod in &part.lods {
                    if lod.edge_length * node.scale > size {
                        break;
                    }
                    triangles = &lod.triangles;
                }
            }
            let (kind, group, row) = item.look.unwrap_or((usize::MAX, usize::MAX, None));
            let state = materials.kinds.get(kind).map(|k| &k.state);
            let call = Call {
                sort: (item.priority, 0.),
                page: item.part,
                bank: item.bank,
                commands: item.commands.clone(),
                kind,
                group,
                row,
                plain: draw.mode & 6 == 0 && if self.grid { seen[0] && !self.reached(node) } else { draw.lights == 0 },
                indices: triangles.look.clone(),
                base_vertex: part.base_vertex,
                instances: item.first_instance..item.first_instance + item.instances,
                shadow_cull: shadow_cull(node, state),
                own: materials.shadow.get(kind).is_some_and(Option::is_some),
            };
            let clear = state.is_some_and(|s| s.pass == Pass::Transparent);
            for (split, (list, seen)) in plan.shadow.iter_mut().zip(&seen[1..]).enumerate() {
                if *seen && !clear {
                    let mut call = call.clone();
                    if !call.commands.is_empty() {
                        let offset = self.compact[call.bank].commands * (split as u32 + 1);
                        call.commands = call.commands.start + offset..call.commands.end + offset;
                    }
                    if !call.own {
                        call.indices = triangles.shape.clone();
                    }
                    append(list, call);
                } else if *seen && split < 2 {
                    plan.clear += self::triangles(std::slice::from_ref(&call));
                }
            }
            if seen[0] && state.is_some() {
                if clear {
                    let middle = sub(node.bounds.center(), eye);
                    let distance = if view.parallel {
                        // The depth of the nearest corner.
                        let back = view.pose.axes[2];
                        let half = scale(sub(node.bounds.max, node.bounds.min), 0.5);
                        -(0..3).map(|i| back[i] * middle[i] + (back[i] * half[i]).abs()).sum::<f64>()
                    } else {
                        length(middle)
                    } - node.sorting_offset;
                    let call = Call { sort: (item.priority, distance), ..call };
                    transparent.push((item.priority, distance, item, call));
                } else {
                    // A shader with an early part would need the picture of that.
                    let again = self.again.iter().find(|(id, _)| *id == node.id && !state.is_some_and(|s| s.early));
                    if let Some((_, priority)) = again {
                        transparent.push((*priority, 0., item, Call { sort: (*priority, 0.), ..call.clone() }));
                    }
                    append(&mut plan.opaque, call);
                }
            }
        }
        plan.opaque.sort_by_key(|c| (c.kind, c.plain, c.group, c.row, c.page, c.indices.start));
        plan.shadow.iter_mut().for_each(|list| sort_shadow(list));
        transparent.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(a.2.order.cmp(&b.2.order)));
        plan.transparent = transparent.into_iter().map(|t| t.3).collect();
        plan
    }
}

/// Index into `Materials::plain_shadow`.
fn shadow_cull(node: &Node, state: Option<&crate::ShaderState>) -> usize {
    if node.cast_shadow == Shadow::DoubleSided {
        return 2;
    }
    match state.map(|s| s.cull) {
        Some(crate::Cull::None) => 2,
        Some(crate::Cull::Front) => 1,
        _ => 0,
    }
}
fn sort_shadow(list: &mut [Call]) {
    list.sort_by_key(|c| {
        (c.own, c.shadow_cull, if c.own { (c.kind, c.group, c.row) } else { (0, 0, None) }, c.page, c.indices.start)
    });
}

/// The instances of a MultiMesh in the world.
fn copies(pose: Pose, data: &[crate::Instance]) -> impl Iterator<Item = Instance> {
    let halves = |v: &[f32]| {
        let h = |i: usize| u32::from(packing::half(v[i]));
        [h(0) | h(1) << 16, h(2) | h(3) << 16]
    };
    let local = pose == Pose::default();
    data.iter().map(move |d| Instance {
        model: if local { Pose::from(d.transform) } else { pose.mul(&Pose::from(d.transform)) }.rows(),
        color: halves(&d.color.to_array()),
        custom: halves(&d.custom),
        ..Default::default()
    })
}

/// The draw lives on each instance. Adjacent copies of the same geometry and
/// material can share one instanced command.
fn append(list: &mut Vec<Call>, call: Call) {
    if let Some(last) = list.last_mut()
        && last.page == call.page
        && last.kind == call.kind
        && last.shadow_cull == call.shadow_cull
        && last.group == call.group
        && last.row == call.row
        && last.plain == call.plain
        && last.commands.is_empty()
        && call.commands.is_empty()
        && last.indices == call.indices
        && last.instances.end == call.instances.start
    {
        last.instances.end = call.instances.end;
    } else {
        list.push(call)
    }
}
