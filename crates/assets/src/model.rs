//! Models: a tree of named nodes and the meshes they show.
//!
//! A kit of parts, a single mesh and a jointed figure are all models. The
//! vertices of every mesh in a model share one set of streams, so a whole kit is
//! uploaded once and a draw picks its part with `first_vertex` and
//! `first_index`. The numbers are those the reference game keeps on the GPU.
use crate::assets::Asset;
use crate::blob;
use crate::figure::{Animation, Finish, Light, Morph, Skin};
use crate::manifest::Kind;
use agentengine_core::{Aabb, Color, Fault, Result, Transform3D, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    /// The number the game uses for a part of a kit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i32>,
    /// Index of the parent, which always comes first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
    /// Relative to the parent.
    pub transform: Transform3D,
    pub visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub name: String,
    pub bounds: Aabb,
    pub surfaces: Vec<Surface>,
}

/// A part of a mesh with one material. Indices count from `first_vertex`, and
/// faces turn clockwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<u32>,
    pub bounds: Aabb,
    pub first_vertex: u32,
    pub vertices: u32,
    pub first_index: u32,
    pub indices: u32,
    /// Coarser versions of the same vertices, from fine to coarse.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lods: Vec<Lod>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lod {
    /// The largest distance, in the units of the mesh, by which this version
    /// differs from the full one.
    pub edge: f32,
    pub first_index: u32,
    pub indices: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    /// The shader that draws it, or nothing for a plain lit surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<String>,
    /// Colour in sRGB numbers, multiplied with the vertex colour.
    pub color: Color,
    pub metallic: f32,
    pub roughness: f32,
    /// How strongly the surface shines in its own colour.
    pub glow: f32,
    /// Which kind of window this is, for the `sector_windows` shader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lens: Option<u32>,
    /// Asset path of the image multiplied with the colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Asset path of the normal map and its strength.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_map: Option<(String, f32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub nodes: Vec<Node>,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub vertices: u32,
    pub indices: u32,
    /// Indices have 4 bytes instead of 2.
    pub wide: bool,
    /// There is a tangent stream.
    pub tangents: bool,
    /// Attributes include a second pair of texture coordinates.
    pub uv2: bool,
    /// What bends the meshes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skins: Vec<Skin>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub animations: Vec<Animation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub morphs: Vec<Morph>,
    /// One for each material, or none at all if every material is plain.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub finishes: Vec<Finish>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<Light>,
    /// What the file had that is not in here, in plain words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// There is a stream of joints and weights.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bends: bool,
    /// How many vertex offsets of morph targets there are.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offsets: u32,
    /// How many numbers the animations have.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub keys: u32,
    #[serde(skip)]
    pub(crate) data: Vec<u8>,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

impl Model {
    /// Three `f32` per vertex.
    pub fn positions(&self) -> &[u8] {
        &self.data[self.ranges()[0].clone()]
    }

    /// Two `unorm16` per vertex. [`octahedral_decode`] is what a shader does.
    pub fn normals(&self) -> &[u8] {
        &self.data[self.ranges()[1].clone()]
    }

    /// Two `unorm16` per vertex, or empty. The second also holds the sign of the
    /// bitangent, as in Godot.
    pub fn tangents(&self) -> &[u8] {
        &self.data[self.ranges()[2].clone()]
    }

    /// Per vertex: colour as `unorm8` x 4, `uv` as two `f32`, then `uv2`.
    pub fn attributes(&self) -> &[u8] {
        &self.data[self.ranges()[3].clone()]
    }

    /// Bytes from one vertex to the next in [`Self::attributes`].
    pub fn attribute_stride(&self) -> usize {
        if self.uv2 { 20 } else { 12 }
    }

    /// `u16`, or `u32` if the model is `wide`.
    pub fn index_data(&self) -> &[u8] {
        &self.data[self.ranges()[4].clone()]
    }

    /// Four joints as `u16` and four weights as `unorm16` per vertex, or empty.
    pub fn influence_data(&self) -> &[u8] {
        &self.data[self.ranges()[5].clone()]
    }

    /// Six `f32` per offset of a morph target: position, then normal.
    pub fn offset_data(&self) -> &[u8] {
        &self.data[self.ranges()[6].clone()]
    }

    pub(crate) fn key_data(&self) -> &[u8] {
        &self.data[self.ranges()[7].clone()]
    }

    fn ranges(&self) -> [Range<usize>; 8] {
        let vertices = self.vertices as usize;
        let mut start = 0;
        let tangent = if self.tangents { 4 } else { 0 };
        let index = self.indices as usize * if self.wide { 4 } else { 2 };
        let sizes = [
            12 * vertices,
            4 * vertices,
            tangent * vertices,
            self.attribute_stride() * vertices,
            index,
            if self.bends { 16 * vertices } else { 0 },
            24 * self.offsets as usize,
            4 * self.keys as usize,
        ];
        sizes.map(|size| {
            start += size;
            start - size..start
        })
    }

    pub fn node(&self, name: &str) -> Option<&Node> {
        self.nodes.iter().find(|node| node.name == name)
    }

    /// The mesh of the part with this number.
    pub fn part(&self, id: i32) -> Option<&Mesh> {
        let node = self.nodes.iter().find(|node| node.id == Some(id))?;
        self.meshes.get(node.mesh? as usize)
    }

    /// Points of one surface, for code that measures or builds on a mesh.
    pub fn points(&self, surface: &Surface) -> Vec<Vec3> {
        self.vertices_of(self.positions(), surface)
            .as_chunks::<12>()
            .0
            .iter()
            .map(|b| bytemuck::pod_read_unaligned::<[f32; 3]>(b).into())
            .collect()
    }

    pub fn directions(&self, surface: &Surface) -> Vec<Vec3> {
        self.vertices_of(self.normals(), surface)
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| octahedral_decode(bytemuck::pod_read_unaligned(b)))
            .collect()
    }

    pub fn colors(&self, surface: &Surface) -> Vec<[u8; 4]> {
        self.vertices_of(self.attributes(), surface)
            .chunks_exact(self.attribute_stride())
            .map(|b| [b[0], b[1], b[2], b[3]])
            .collect()
    }

    pub fn uvs(&self, surface: &Surface) -> Vec<Vec2> {
        self.pairs(surface, 4)
    }

    /// Empty if the model has none.
    pub fn uvs2(&self, surface: &Surface) -> Vec<Vec2> {
        if self.uv2 { self.pairs(surface, 12) } else { Vec::new() }
    }

    pub(crate) fn stored_tangents(&self, surface: &Surface) -> Vec<[u16; 2]> {
        let rows = self.vertices_of(self.tangents(), surface).as_chunks::<4>().0;
        rows.iter().map(|b| bytemuck::pod_read_unaligned(b)).collect()
    }

    fn pairs(&self, surface: &Surface, at: usize) -> Vec<Vec2> {
        let rows = self.vertices_of(self.attributes(), surface).chunks_exact(self.attribute_stride());
        rows.map(|b| bytemuck::pod_read_unaligned::<[f32; 2]>(&b[at..at + 8]).into()).collect()
    }

    fn vertices_of<'a>(&self, stream: &'a [u8], surface: &Surface) -> &'a [u8] {
        let stride = stream.len() / self.vertices.max(1) as usize;
        &stream[surface.first_vertex as usize * stride..][..surface.vertices as usize * stride]
    }

    /// Corners of the triangles, counted from the first vertex of the surface.
    pub fn corners(&self, first: u32, count: u32) -> Vec<u32> {
        let range = first as usize..(first + count) as usize;
        if self.wide {
            self.index_data().as_chunks::<4>().0[range].iter().map(|b| u32::from_le_bytes(*b)).collect()
        } else {
            self.index_data().as_chunks::<2>().0[range].iter().map(|b| u16::from_le_bytes(*b).into()).collect()
        }
    }

    /// Put more corners after those there are.
    pub(crate) fn add_corners(&mut self, corners: &[u32]) {
        let end = self.ranges()[4].end;
        let bytes: Vec<u8> = if self.wide {
            corners.iter().flat_map(|c| c.to_le_bytes()).collect()
        } else {
            corners.iter().flat_map(|c| (*c as u16).to_le_bytes()).collect()
        };
        self.data.splice(end..end, bytes);
        self.indices += corners.len() as u32;
    }

    pub(crate) fn encode(mut self) -> Result<Vec<u8>> {
        let data = std::mem::take(&mut self.data);
        blob::pack(&self, data)
    }

    /// Make sure that no later access can leave the streams.
    pub(crate) fn checked(self) -> Result<Self> {
        let bad = |what: String| Err(Fault::new(what).fix("export the model again"));
        if self.ranges()[7].end != self.data.len() {
            return bad(format!("{} bytes of vertices instead of {}", self.data.len(), self.ranges()[7].end));
        }
        for (i, node) in self.nodes.iter().enumerate() {
            if node.parent.is_some_and(|p| p as usize >= i)
                || node.mesh.is_some_and(|m| m as usize >= self.meshes.len())
            {
                return bad(format!("node {} refers to something that is not there", node.name));
            }
        }
        for mesh in &self.meshes {
            for surface in &mesh.surfaces {
                let levels = surface
                    .lods
                    .iter()
                    .map(|l| (l.first_index, l.indices))
                    .chain([(surface.first_index, surface.indices)]);
                let fits = |first: u32, count: u32, all: u32| first.checked_add(count).is_some_and(|end| end <= all);
                if !fits(surface.first_vertex, surface.vertices, self.vertices)
                    || surface.material.is_some_and(|m| m as usize >= self.materials.len())
                    || levels
                        .clone()
                        .any(|(first, count)| !fits(first, count, self.indices) || !count.is_multiple_of(3))
                {
                    return bad(format!("a surface of {} is out of range", mesh.name));
                }
            }
        }
        self.check_figure()?;
        Ok(self)
    }
}

impl Asset for Model {
    const KIND: Kind = Kind::Model;

    fn decode(_path: &str, bytes: &[u8]) -> Result<Self> {
        let (mut model, data): (Self, _) = blob::unpack(bytes)?;
        model.data = data;
        model.checked()
    }
}

/// A direction as a point on an unfolded octahedron, as Godot does it but
/// rounded to the nearest code. Godot cuts off, which moves a normal a little
/// each time it is stored.
pub fn octahedral_encode(v: Vec3) -> [u16; 2] {
    octahedral(v).map(unorm16)
}

fn unorm16(n: f32) -> u16 {
    (n * 65535.0).round() as u16
}

/// The point in the unit square for a direction.
fn octahedral(v: Vec3) -> [f32; 2] {
    let size = v.x.abs() + v.y.abs() + v.z.abs();
    let (x, y, z) = if size > 0.0 { (v.x / size, v.y / size, v.z / size) } else { (0.0, 0.0, 1.0) };
    let sign = |n: f32| if n >= 0.0 { 1.0 } else { -1.0 };
    let (x, y) = if z >= 0.0 { (x, y) } else { ((1.0 - y.abs()) * sign(x), (1.0 - x.abs()) * sign(y)) };
    [x * 0.5 + 0.5, y * 0.5 + 0.5]
}

pub fn octahedral_decode(code: [u16; 2]) -> Vec3 {
    let [x, y] = code.map(|n| f32::from(n) / 65535.0 * 2.0 - 1.0);
    let z = 1.0 - x.abs() - y.abs();
    let fold = (-z).max(0.0);
    let v = Vec3::new(x + if x >= 0.0 { -fold } else { fold }, y + if y >= 0.0 { -fold } else { fold }, z);
    let length = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    Vec3::new(v.x / length, v.y / length, v.z / length)
}

/// The sign of the bitangent goes into the half of the second number.
pub(crate) fn tangent_encode([x, y, z, sign]: [f32; 4]) -> [u16; 2] {
    let [u, v] = octahedral(Vec3::new(x, y, z));
    // Zero would lose the sign.
    let v = v.max(1.0 / 32767.0) * 0.5 + 0.5;
    [u, if sign >= 0.0 { v } else { 1.0 - v }].map(unorm16)
}

pub(crate) fn tangent_decode([u, v]: [u16; 2]) -> [f32; 4] {
    let half = f32::from(v) / 65535.0;
    let (sign, half) = if half >= 0.5 { (1.0, half) } else { (-1.0, 1.0 - half) };
    let t = octahedral_decode([u, unorm16(half * 2.0 - 1.0)]);
    [t.x, t.y, t.z, sign]
}

#[test]
fn octahedral_codes_survive() {
    // Codes on the seam have a twin with the same direction, so compare those.
    for x in (0..=65535u32).step_by(257) {
        for y in (0..=65535u32).step_by(255) {
            let code = [x as u16, y as u16];
            let v = octahedral_decode(code);
            let again = octahedral_encode(v);
            let w = octahedral_decode(again);
            assert!(
                again == code || (v.x - w.x).abs() + (v.y - w.y).abs() + (v.z - w.z).abs() < 1e-6,
                "{code:?} {again:?}"
            );
        }
    }
}
