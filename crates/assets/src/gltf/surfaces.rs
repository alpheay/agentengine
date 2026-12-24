//! The vertices of a glTF file as the streams of a [`Model`].
use super::reader::Reader;
use super::source::{Mesh as SourceMesh, Primitive};
use crate::figure::Morph;
use crate::model::{Lod, Mesh, Model, Surface, octahedral_encode, tangent_encode};
use agentengine_core::{Aabb, Fault, Result, Vec3};

#[derive(Default)]
pub(super) struct Streams {
    positions: Vec<u8>,
    normals: Vec<u8>,
    /// Filled up with zeros where a surface has none.
    tangents: Vec<u8>,
    has_tangents: bool,
    /// Colour, uv and uv2.
    attributes: Vec<[u8; 20]>,
    has_uv2: bool,
    corners: Vec<u32>,
    wide: bool,
    /// Joints and weights, filled up with zeros where a surface has none.
    influences: Vec<u8>,
    bends: bool,
    /// Of morph targets: position and normal.
    offsets: Vec<[f32; 6]>,
    pub morphs: Vec<Morph>,
    pub keys: Vec<f32>,
}

/// The vertices of one surface, as far as the file has them.
struct Vertices {
    points: Vec<Vec3>,
    normals: Option<Vec<Vec3>>,
    tangents: Option<Vec<[f32; 4]>>,
    colors: Option<Vec<[u8; 4]>>,
    uvs: Option<Vec<[f32; 2]>>,
    uvs2: Option<Vec<[f32; 2]>>,
    influences: Option<Vec<([u16; 4], [f32; 4])>>,
    targets: Vec<Vec<[f32; 6]>>,
}

impl Vertices {
    fn read(reader: &Reader, primitive: &Primitive, mesh: &str) -> Result<Option<Self>> {
        let find = |name: &str| primitive.attributes.get(name).copied();
        let Some(position) = find("POSITION") else {
            reader.note(format!("a surface of {mesh} has no positions and is left out"));
            return Ok(None);
        };
        let vectors = |index: usize, count| -> Result<Vec<Vec3>> {
            Ok(reader.numbers::<3>(index, count)?.into_iter().map(Vec3::from).collect())
        };
        let points = vectors(position, None)?;
        let positions = points.len();
        let count = Some(positions);
        let normals = find("NORMAL").map(|i| vectors(i, count)).transpose()?;
        let targets = primitive
            .targets
            .iter()
            .map(|target| {
                let part = |name: &str| target.get(name).map(|i| reader.numbers::<3>(*i, count)).transpose();
                let (points, turns) = (part("POSITION")?, part("NORMAL")?.filter(|_| normals.is_some()));
                let at = |list: &Option<Vec<[f32; 3]>>, i: usize| list.as_ref().map_or([0.0; 3], |list| list[i]);
                let row = |i| {
                    let ([x, y, z], [a, b, c]) = (at(&points, i), at(&turns, i));
                    [x, y, z, a, b, c]
                };
                Ok((0..positions).map(row).collect())
            })
            .collect::<Result<_>>()?;
        for name in primitive.attributes.keys() {
            let known = ["POSITION", "NORMAL", "TANGENT", "COLOR_0", "TEXCOORD_0", "TEXCOORD_1"].contains(&&**name);
            if !(known || name.starts_with('_') || name.starts_with("JOINTS_") || name.starts_with("WEIGHTS_")) {
                reader.note(format!("{mesh} has {name}, which is not read"));
            }
        }
        Ok(Some(Self {
            // Without normals, tangents mean nothing.
            tangents: find("TANGENT")
                .filter(|_| normals.is_some())
                .map(|i| reader.numbers::<4>(i, count))
                .transpose()?,
            normals,
            colors: find("COLOR_0").map(|i| reader.colors(i, points.len())).transpose()?,
            uvs: find("TEXCOORD_0").map(|i| reader.numbers::<2>(i, count)).transpose()?,
            uvs2: find("TEXCOORD_1").map(|i| reader.numbers::<2>(i, count)).transpose()?,
            influences: influences(reader, primitive, points.len(), mesh)?,
            targets,
            points,
        }))
    }

    /// Give each corner a vertex of its own, with the normal of its face.
    fn flatten(&mut self, corners: &mut Vec<u32>) {
        fn pick<T: Copy>(list: &mut Vec<T>, corners: &[u32]) {
            *list = corners.iter().map(|c| list[*c as usize]).collect();
        }
        pick(&mut self.points, corners);
        self.colors.iter_mut().for_each(|list| pick(list, corners));
        self.uvs.iter_mut().for_each(|list| pick(list, corners));
        self.uvs2.iter_mut().for_each(|list| pick(list, corners));
        self.influences.iter_mut().for_each(|list| pick(list, corners));
        self.targets.iter_mut().for_each(|list| pick(list, corners));
        let normal = |[a, b, c]: &[Vec3; 3]| {
            // Clockwise by now.
            let n = (*c - *a).cross(*b - *a);
            let length = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
            if length > 0.0 { Vec3::new(n.x / length, n.y / length, n.z / length) } else { Vec3::new(0.0, 1.0, 0.0) }
        };
        self.normals = Some(self.points.as_chunks::<3>().0.iter().flat_map(|face| [normal(face); 3]).collect());
        *corners = (0..corners.len() as u32).collect();
    }
}

/// The four strongest joints of each vertex, with weights that add up to one.
fn influences(
    reader: &Reader,
    primitive: &Primitive,
    count: usize,
    mesh: &str,
) -> Result<Option<Vec<([u16; 4], [f32; 4])>>> {
    let mut all: Vec<Vec<(u32, f32)>> = Vec::new();
    for set in 0.. {
        let part = |name: &str| primitive.attributes.get(&format!("{name}_{set}")).copied();
        let (Some(joints), Some(weights)) = (part("JOINTS"), part("WEIGHTS")) else { break };
        let joints = reader.integers::<4>(joints, Some(count))?;
        let weights = reader.numbers::<4>(weights, Some(count))?;
        all.resize(count, Vec::new());
        for ((list, joints), weights) in all.iter_mut().zip(joints).zip(weights) {
            list.extend(joints.into_iter().zip(weights).filter(|(_, weight)| *weight > 0.0));
        }
    }
    if all.is_empty() {
        return Ok(None);
    }
    let (mut many, mut uneven, mut loose) = (0, 0, 0);
    let reduce = |mut list: Vec<(u32, f32)>| {
        let whole: f32 = list.iter().map(|(_, weight)| weight).sum();
        many += usize::from(list.len() > 4);
        uneven += usize::from(!list.is_empty() && (whole - 1.0).abs() > 0.02);
        // The first of equal ones stays first.
        list.sort_by(|a, b| b.1.total_cmp(&a.1));
        list.truncate(4);
        let kept: f32 = list.iter().map(|(_, weight)| weight).sum();
        let (mut joints, mut weights) = ([0; 4], [0.0; 4]);
        for (i, (joint, weight)) in list.iter().enumerate() {
            joints[i] = u16::try_from(*joint).unwrap_or(u16::MAX);
            weights[i] = weight / kept;
        }
        if !(kept > 0.0 && kept.is_finite()) {
            loose += 1;
            (joints, weights) = ([0; 4], [1.0, 0.0, 0.0, 0.0]);
        }
        (joints, weights)
    };
    let rows = all.into_iter().map(reduce).collect();
    if many > 0 {
        reader.note(format!("{many} vertices of {mesh} hang on more than 4 joints, the strongest 4 are kept"));
    }
    if uneven > 0 {
        reader.note(format!("the weights of {uneven} vertices of {mesh} did not add up to 1 and were scaled"));
    }
    if loose > 0 {
        reader.note(format!("{loose} vertices of {mesh} hang on no joint and follow the first one"));
    }
    Ok(Some(rows))
}

impl Streams {
    pub fn add_mesh(&mut self, reader: &Reader, index: usize, mesh: &SourceMesh) -> Result<Mesh> {
        let mut surfaces = Vec::with_capacity(mesh.primitives.len());
        let mut first = Vec::new();
        let targets = mesh.primitives.iter().map(|p| p.targets.len()).max().unwrap_or(0);
        for primitive in &mesh.primitives {
            let start = self.offsets.len() as u32;
            if let Some(surface) = self.add_surface(reader, primitive, &mesh.name)? {
                // Every surface has as many targets as the mesh, some of them empty.
                self.offsets.resize(start as usize + targets * surface.vertices as usize, [0.0; 6]);
                first.push(start);
                surfaces.push(surface);
            }
        }
        if targets > 0 {
            let name = |i| mesh.extras.target_names.get(i).cloned().unwrap_or_else(|| format!("target{i}"));
            let mut weights = mesh.weights.clone().unwrap_or_default();
            weights.resize(targets, 0.0);
            self.morphs.push(Morph { mesh: index as u32, names: (0..targets).map(name).collect(), weights, first });
        }
        let bounds = surfaces.iter().map(|s| s.bounds).reduce(merge).unwrap_or_default();
        Ok(Mesh { name: mesh.name.clone(), bounds, surfaces })
    }

    fn add_surface(&mut self, reader: &Reader, primitive: &Primitive, mesh: &str) -> Result<Option<Surface>> {
        let mode = primitive.mode.unwrap_or(4);
        if !(4..=6).contains(&mode) {
            reader.note(format!("{mesh} has points or lines, which are left out"));
            return Ok(None);
        }
        for name in ["KHR_draco_mesh_compression", "EXT_meshopt_compression"] {
            if primitive.extensions.contains_key(name) {
                return Err(compressed(name));
            }
        }
        let Some(mut from) = Vertices::read(reader, primitive, mesh)? else { return Ok(None) };
        let mut lods = &primitive.extras.lods[..];
        let mut corners = reader.corners(primitive.indices, mode, from.points.len() as u32)?;
        if from.normals.is_none() {
            from.flatten(&mut corners);
            if !lods.is_empty() {
                reader.note(format!("{mesh} has levels of detail but no normals, so the levels are left out"));
                lods = &[];
            }
        }
        let bounds =
            bounds(&from.points).ok_or_else(|| Fault::new("a surface without points, or with infinite ones"))?;

        let vertices = from.points.len() as u32;
        let first_vertex = self.attributes.len() as u32;
        self.push_vertices(from);
        self.wide |= vertices > 1 << 16;
        let (first_index, indices) = self.push_corners(corners);
        let lods = lods
            .iter()
            .map(|lod| {
                let corners = reader.corners(Some(lod.indices), 4, vertices)?;
                let (first_index, indices) = self.push_corners(corners);
                Ok(Lod { edge: lod.edge, first_index, indices })
            })
            .collect::<Result<_>>()?;
        Ok(Some(Surface { material: primitive.material, bounds, first_vertex, vertices, first_index, indices, lods }))
    }

    fn push_vertices(&mut self, from: Vertices) {
        let count = from.points.len();
        self.positions.extend(from.points.iter().flat_map(|p| [p.x, p.y, p.z]).flat_map(f32::to_le_bytes));
        let push = |stream: &mut Vec<u8>, code: [u16; 2]| stream.extend(code.iter().flat_map(|n| n.to_le_bytes()));
        for normal in from.normals.iter().flatten() {
            push(&mut self.normals, octahedral_encode(*normal));
        }
        match &from.tangents {
            Some(list) => list.iter().for_each(|t| push(&mut self.tangents, tangent_encode(*t))),
            None => self.tangents.resize(self.tangents.len() + 4 * count, 0),
        }
        self.has_tangents |= from.tangents.is_some();
        self.has_uv2 |= from.uvs2.is_some();
        let pair = |list: &Option<Vec<[f32; 2]>>, i: usize| {
            let [u, v] = list.as_ref().map_or([0.0; 2], |list| list[i]).map(f32::to_le_bytes);
            [u[0], u[1], u[2], u[3], v[0], v[1], v[2], v[3]]
        };
        for i in 0..count {
            let mut row = [0; 20];
            row[..4].copy_from_slice(&from.colors.as_ref().map_or([255; 4], |list| list[i]));
            row[4..12].copy_from_slice(&pair(&from.uvs, i));
            row[12..].copy_from_slice(&pair(&from.uvs2, i));
            self.attributes.push(row);
        }
        match &from.influences {
            Some(list) => self.influences.extend(list.iter().flat_map(influence_code)),
            None => self.influences.resize(self.influences.len() + 16 * count, 0),
        }
        self.bends |= from.influences.is_some();
        self.offsets.extend(from.targets.into_iter().flatten());
    }

    fn push_corners(&mut self, corners: Vec<u32>) -> (u32, u32) {
        let first = self.corners.len() as u32;
        self.corners.extend(&corners);
        (first, corners.len() as u32)
    }

    pub fn finish(self, mut model: Model) -> Result<Model> {
        model.vertices = self.attributes.len() as u32;
        model.indices = self.corners.len() as u32;
        (model.wide, model.tangents, model.uv2) = (self.wide, self.has_tangents, self.has_uv2);
        (model.bends, model.offsets, model.keys) = (self.bends, self.offsets.len() as u32, self.keys.len() as u32);
        model.morphs = self.morphs;
        let mut data = self.positions;
        data.extend(self.normals);
        if self.has_tangents {
            data.extend(self.tangents);
        }
        let stride = model.attribute_stride();
        data.extend(self.attributes.iter().flat_map(|row| &row[..stride]));
        if self.wide {
            data.extend(self.corners.iter().flat_map(|c| c.to_le_bytes()));
        } else {
            data.extend(self.corners.iter().flat_map(|c| (*c as u16).to_le_bytes()));
        }
        if self.bends {
            data.extend(self.influences);
        }
        data.extend(self.offsets.as_flattened().iter().flat_map(|n| n.to_le_bytes()));
        data.extend(self.keys.iter().flat_map(|n| n.to_le_bytes()));
        model.data = data;
        model.checked()
    }
}

pub(super) fn compressed(name: &str) -> Fault {
    Fault::new(format!("its vertices are compressed with {name}, which is not read"))
        .fix("export it without compression")
}

/// The weights add up to exactly one after rounding too, or a figure would shrink a little.
fn influence_code((joints, weights): &([u16; 4], [f32; 4])) -> [u8; 16] {
    let mut code = weights.map(|w| (w * 65535.0).round() as u16);
    // The first is the strongest.
    code[0] = 65535 - code[1..].iter().fold(0u16, |sum, w| sum.saturating_add(*w));
    let [a, b, c, d] = *joints;
    bytemuck::cast([a, b, c, d, code[0], code[1], code[2], code[3]].map(u16::to_le))
}

/// The size of a flat surface across it, as in Godot, so that its box is never
/// empty.
const THINNEST: f32 = 1e-5;

fn bounds(points: &[Vec3]) -> Option<Aabb> {
    let (mut low, mut high) = (*points.first()?, *points.first()?);
    for p in points {
        if !p.is_finite() {
            return None;
        }
        low = Vec3::new(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z));
        high = Vec3::new(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z));
    }
    let size = high - low;
    Some(Aabb { position: low, size: Vec3::new(size.x.max(THINNEST), size.y.max(THINNEST), size.z.max(THINNEST)) })
}

fn merge(a: Aabb, b: Aabb) -> Aabb {
    let (a_end, b_end) = (a.position + a.size, b.position + b.size);
    let low = Vec3::new(a.position.x.min(b.position.x), a.position.y.min(b.position.y), a.position.z.min(b.position.z));
    let high = Vec3::new(a_end.x.max(b_end.x), a_end.y.max(b_end.y), a_end.z.max(b_end.z));
    Aabb { position: low, size: high - low }
}
