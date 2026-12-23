//! Reading models from glTF 2.0, the format they are kept in.
//!
//! Only what the game uses is read, and anything else is a fault, so nothing in
//! a file is lost without notice. `extras` carry what glTF has no field for:
//! part numbers, hidden nodes, levels of detail and Godot's sRGB colours.
use crate::model::{Lod, Material, Mesh, Model, Node, Surface, octahedral_encode, tangent_encode};
use agentengine_core::{Aabb, Basis, Color, Fault, Result, Transform3D, Vec3};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Document {
    #[serde(rename = "asset")]
    _asset: serde_json::Value,
    #[serde(default, rename = "scene")]
    _scene: usize,
    scenes: Vec<Scene>,
    nodes: Vec<SourceNode>,
    #[serde(default)]
    meshes: Vec<SourceMesh>,
    #[serde(default)]
    materials: Vec<SourceMaterial>,
    #[serde(default)]
    textures: Vec<SourceTexture>,
    #[serde(default)]
    images: Vec<SourceImage>,
    #[serde(default)]
    accessors: Vec<Accessor>,
    #[serde(default)]
    buffer_views: Vec<View>,
    #[serde(default)]
    buffers: Vec<Buffer>,
}

#[derive(Deserialize)]
struct Scene {
    nodes: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceNode {
    #[serde(default)]
    name: String,
    mesh: Option<u32>,
    #[serde(default)]
    children: Vec<usize>,
    translation: Option<[f32; 3]>,
    matrix: Option<[f32; 16]>,
    #[serde(default)]
    extras: NodeExtras,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct NodeExtras {
    id: Option<i32>,
    visible: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceMesh {
    #[serde(default)]
    name: String,
    primitives: Vec<Primitive>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Primitive {
    attributes: Attributes,
    indices: usize,
    material: Option<u32>,
    #[serde(default)]
    extras: PrimitiveExtras,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Attributes {
    #[serde(rename = "POSITION")]
    position: usize,
    #[serde(rename = "NORMAL")]
    normal: usize,
    #[serde(rename = "TANGENT")]
    tangent: Option<usize>,
    #[serde(rename = "COLOR_0")]
    color: usize,
    #[serde(rename = "TEXCOORD_0")]
    uv: usize,
    #[serde(rename = "TEXCOORD_1")]
    uv2: Option<usize>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PrimitiveExtras {
    #[serde(default)]
    lods: Vec<SourceLod>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceLod {
    edge: f32,
    indices: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SourceMaterial {
    #[serde(default)]
    name: String,
    #[serde(default)]
    pbr_metallic_roughness: Pbr,
    normal_texture: Option<TextureUse>,
    #[serde(default)]
    extras: MaterialExtras,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Pbr {
    base_color_texture: Option<TextureUse>,
    metallic_factor: Option<f32>,
    roughness_factor: Option<f32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TextureUse {
    index: usize,
    scale: Option<f32>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct MaterialExtras {
    shader: Option<String>,
    color: Option<Color>,
    glow: Option<f32>,
    lens: Option<u32>,
}

#[derive(Deserialize)]
struct SourceTexture {
    source: usize,
}

#[derive(Deserialize)]
struct SourceImage {
    uri: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Accessor {
    buffer_view: usize,
    #[serde(default)]
    byte_offset: usize,
    component_type: u32,
    #[serde(default)]
    normalized: bool,
    count: usize,
    #[serde(rename = "type")]
    shape: String,
    #[serde(default, rename = "min")]
    _min: Vec<f32>,
    #[serde(default, rename = "max")]
    _max: Vec<f32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct View {
    buffer: usize,
    #[serde(default)]
    byte_offset: usize,
    byte_length: usize,
    byte_stride: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Buffer {
    uri: String,
    byte_length: usize,
}

const F32: u32 = 5126;
const U32: u32 = 5125;
const U16: u32 = 5123;
const U8: u32 = 5121;

struct Reader<'a> {
    document: &'a Document,
    /// The one buffer.
    data: &'a [u8],
}

impl Reader<'_> {
    /// The elements of an accessor, each `N` bytes.
    fn elements<const N: usize>(
        &self,
        index: usize,
        shape: &str,
        component: u32,
        count: Option<usize>,
    ) -> Result<Vec<[u8; N]>> {
        let bad = |what: &str| Fault::new(format!("accessor {index} {what}")).fix("export the model again");
        let accessor = self.document.accessors.get(index).ok_or_else(|| bad("is missing"))?;
        if accessor.shape != shape || accessor.component_type != component || accessor.normalized != (component == U8) {
            return Err(bad(&format!(
                "is a {} of type {}, not a {shape} of type {component}",
                accessor.shape, accessor.component_type
            )));
        }
        if count.is_some_and(|count| count != accessor.count) {
            return Err(bad("has another length than the positions"));
        }
        let view = self
            .document
            .buffer_views
            .get(accessor.buffer_view)
            .filter(|v| v.buffer == 0)
            .ok_or_else(|| bad("has no data"))?;
        if view.byte_stride.is_some_and(|stride| stride != N) {
            return Err(bad("is interleaved"));
        }
        let end = accessor
            .count
            .checked_mul(N)
            .and_then(|size| size.checked_add(accessor.byte_offset))
            .filter(|end| *end <= view.byte_length);
        let bytes = end
            .and_then(|end| self.data.get(view.byte_offset..)?.get(accessor.byte_offset..end))
            .ok_or_else(|| bad("reaches past the end of the data"))?;
        Ok(bytes.as_chunks::<N>().0.to_vec())
    }

    /// Triangles, turned clockwise.
    fn corners(&self, index: usize, vertices: u32) -> Result<Vec<u32>> {
        let wide = self.document.accessors.get(index).is_some_and(|a| a.component_type == U32);
        let mut corners: Vec<u32> = if wide {
            self.elements::<4>(index, "SCALAR", U32, None)?.into_iter().map(u32::from_le_bytes).collect()
        } else {
            self.elements::<2>(index, "SCALAR", U16, None)?.into_iter().map(|b| u16::from_le_bytes(b).into()).collect()
        };
        if !corners.len().is_multiple_of(3) || corners.iter().any(|c| *c >= vertices) {
            return Err(Fault::new(format!("accessor {index} does not describe triangles of its {vertices} vertices"))
                .fix("export the model again"));
        }
        for face in corners.as_chunks_mut::<3>().0 {
            face.swap(1, 2);
        }
        Ok(corners)
    }

    fn image(&self, texture: &TextureUse, folder: &str) -> Result<String> {
        let source = self.document.textures.get(texture.index).and_then(|t| self.document.images.get(t.source));
        source
            .map(|image| format!("{folder}{}", image.uri))
            .ok_or_else(|| Fault::new(format!("texture {} is missing", texture.index)))
    }
}

/// `name` is the asset path of the file and `data` the content of the `.bin`
/// file beside it.
pub(crate) fn cook(name: &str, text: &[u8], data: &[u8]) -> Result<Model> {
    let document: Document =
        serde_json::from_slice(text).map_err(|e| Fault::new(e.to_string()).at("", e.line() as u32))?;
    let (folder, file) = name.rsplit_once('/').map_or(("", name), |(folder, file)| (&name[..folder.len() + 1], file));
    let binary = file.replace(".gltf", ".bin");
    if !matches!(&document.buffers[..], [buffer] if buffer.uri == binary && buffer.byte_length == data.len()) {
        return Err(
            Fault::new(format!("its data is not one {binary} of {} bytes", data.len())).fix("export both files again")
        );
    }
    let reader = Reader { document: &document, data };
    let mut streams = Streams::default();
    let meshes = document
        .meshes
        .iter()
        .map(|mesh| {
            streams
                .add_mesh(&reader, mesh)
                .map_err(|fault| Fault { cause: format!("{}: {}", mesh.name, fault.cause), ..fault })
        })
        .collect::<Result<_>>()?;
    let materials = document
        .materials
        .iter()
        .map(|m| {
            Ok(Material {
                name: m.name.clone(),
                shader: m.extras.shader.clone(),
                color: m.extras.color.unwrap_or(Color::ONE),
                metallic: m.pbr_metallic_roughness.metallic_factor.unwrap_or(1.0),
                roughness: m.pbr_metallic_roughness.roughness_factor.unwrap_or(1.0),
                glow: m.extras.glow.unwrap_or(0.0),
                lens: m.extras.lens,
                image: m
                    .pbr_metallic_roughness
                    .base_color_texture
                    .as_ref()
                    .map(|t| reader.image(t, folder))
                    .transpose()?,
                normal_map: m
                    .normal_texture
                    .as_ref()
                    .map(|t| Ok::<_, Fault>((reader.image(t, folder)?, t.scale.unwrap_or(1.0))))
                    .transpose()?,
            })
        })
        .collect::<Result<_>>()?;
    streams.finish(Model { nodes: nodes(&document)?, meshes, materials, ..Model::default() })
}

/// The tree in the order parent, then children.
fn nodes(document: &Document) -> Result<Vec<Node>> {
    let mut found: Vec<Node> = Vec::with_capacity(document.nodes.len());
    let mut todo: Vec<(usize, Option<u32>)> =
        document.scenes.iter().flat_map(|s| &s.nodes).rev().map(|i| (*i, None)).collect();
    while let Some((index, parent)) = todo.pop() {
        let node = document.nodes.get(index).ok_or_else(|| Fault::new(format!("node {index} is missing")))?;
        if found.len() == document.nodes.len() {
            return Err(Fault::new(format!("node {} has two parents", node.name)));
        }
        todo.extend(node.children.iter().rev().map(|child| (*child, Some(found.len() as u32))));
        let mut transform = Transform3D::IDENTITY;
        if let Some(m) = node.matrix {
            let row = |i: usize| Vec3::new(m[i], m[4 + i], m[8 + i]);
            transform =
                Transform3D { basis: Basis { rows: [row(0), row(1), row(2)] }, origin: Vec3::new(m[12], m[13], m[14]) };
        } else if let Some(at) = node.translation {
            transform.origin = at.into();
        }
        found.push(Node {
            name: node.name.clone(),
            id: node.extras.id,
            parent,
            transform,
            visible: node.extras.visible.unwrap_or(true),
            mesh: node.mesh,
        });
    }
    if found.len() != document.nodes.len() {
        return Err(Fault::new("some nodes are in no scene").fix("export the model again"));
    }
    Ok(found)
}

#[derive(Default)]
struct Streams {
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
}

impl Streams {
    fn add_mesh(&mut self, reader: &Reader, mesh: &SourceMesh) -> Result<Mesh> {
        let surfaces = mesh.primitives.iter().map(|p| self.add_surface(reader, p)).collect::<Result<Vec<_>>>()?;
        let bounds = surfaces.iter().map(|s| s.bounds).reduce(merge).unwrap_or_default();
        Ok(Mesh { name: mesh.name.clone(), bounds, surfaces })
    }

    fn add_surface(&mut self, reader: &Reader, primitive: &Primitive) -> Result<Surface> {
        let from = &primitive.attributes;
        let positions = reader.elements::<12>(from.position, "VEC3", F32, None)?;
        let count = Some(positions.len());
        let normals = reader.elements::<12>(from.normal, "VEC3", F32, count)?;
        let colors = reader.elements::<4>(from.color, "VEC4", U8, count)?;
        let uvs = reader.elements::<8>(from.uv, "VEC2", F32, count)?;
        let uvs2 = from.uv2.map(|i| reader.elements::<8>(i, "VEC2", F32, count)).transpose()?;
        let tangents = from.tangent.map(|i| reader.elements::<16>(i, "VEC4", F32, count)).transpose()?;
        let points: Vec<Vec3> = positions.iter().map(|b| bytemuck::pod_read_unaligned::<[f32; 3]>(b).into()).collect();
        let bounds = bounds(&points).ok_or_else(|| Fault::new("a surface without points, or with infinite ones"))?;

        let first_vertex = self.attributes.len() as u32;
        self.positions.extend(positions.as_flattened());
        let push = |stream: &mut Vec<u8>, code: [u16; 2]| stream.extend(code.iter().flat_map(|n| n.to_le_bytes()));
        for normal in &normals {
            push(&mut self.normals, octahedral_encode(bytemuck::pod_read_unaligned::<[f32; 3]>(normal).into()));
        }
        match &tangents {
            Some(list) => {
                list.iter().for_each(|t| push(&mut self.tangents, tangent_encode(bytemuck::pod_read_unaligned(t))))
            }
            None => self.tangents.resize(self.tangents.len() + 4 * points.len(), 0),
        }
        self.has_tangents |= tangents.is_some();
        self.has_uv2 |= uvs2.is_some();
        for i in 0..points.len() {
            let mut row = [0; 20];
            row[..4].copy_from_slice(&colors[i]);
            row[4..12].copy_from_slice(&uvs[i]);
            if let Some(uvs2) = &uvs2 {
                row[12..].copy_from_slice(&uvs2[i]);
            }
            self.attributes.push(row);
        }

        let vertices = points.len() as u32;
        self.wide |= vertices > 1 << 16;
        let (first_index, indices) = self.add_corners(reader, primitive.indices, vertices)?;
        let lods = primitive
            .extras
            .lods
            .iter()
            .map(|lod| {
                let (first_index, indices) = self.add_corners(reader, lod.indices, vertices)?;
                Ok(Lod { edge: lod.edge, first_index, indices })
            })
            .collect::<Result<_>>()?;
        Ok(Surface { material: primitive.material, bounds, first_vertex, vertices, first_index, indices, lods })
    }

    fn add_corners(&mut self, reader: &Reader, index: usize, vertices: u32) -> Result<(u32, u32)> {
        let corners = reader.corners(index, vertices)?;
        let first = self.corners.len() as u32;
        self.corners.extend(&corners);
        Ok((first, corners.len() as u32))
    }

    fn finish(self, mut model: Model) -> Result<Model> {
        model.vertices = self.attributes.len() as u32;
        model.indices = self.corners.len() as u32;
        (model.wide, model.tangents, model.uv2) = (self.wide, self.has_tangents, self.has_uv2);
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
        model.data = data;
        model.checked()
    }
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Asset;

    /// One triangle below a node with a mount.
    pub(crate) fn triangle() -> (String, Vec<u8>) {
        let mut data = Vec::new();
        let mut floats = |list: &[f32]| data.extend(list.iter().flat_map(|n| n.to_le_bytes()));
        floats(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0]);
        floats(&[0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0]);
        floats(&[0.0, 0.5, 1.0, 1.5, 2.0, 2.5]);
        data.extend([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        data.extend([0, 0, 1, 0, 2, 0]);
        let text = r#"{
"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [1]}],
"nodes": [
	{"name": "mount", "translation": [0, 3, 0]},
	{"name": "part", "mesh": 0, "children": [0], "extras": {"id": 7, "visible": false}}
],
"meshes": [{"name": "Tri", "primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2, "COLOR_0": 3}, "indices": 4}]}],
"accessors": [
	{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
	{"bufferView": 0, "byteOffset": 36, "componentType": 5126, "count": 3, "type": "VEC3"},
	{"bufferView": 0, "byteOffset": 72, "componentType": 5126, "count": 3, "type": "VEC2"},
	{"bufferView": 0, "byteOffset": 96, "componentType": 5121, "normalized": true, "count": 3, "type": "VEC4"},
	{"bufferView": 0, "byteOffset": 108, "componentType": 5123, "count": 3, "type": "SCALAR"}
],
"bufferViews": [{"buffer": 0, "byteLength": 114}], "buffers": [{"uri": "tri.bin", "byteLength": 114}]
}"#;
        (text.into(), data)
    }

    #[test]
    fn reads_a_model() {
        let (text, data) = triangle();
        let model = cook("kits/tri.gltf", text.as_bytes(), &data).unwrap();
        let model = Model::decode("", &model.encode().unwrap()).unwrap();
        assert_eq!((model.nodes[0].name.as_str(), model.nodes[0].id, model.nodes[0].visible), ("part", Some(7), false));
        assert_eq!((model.nodes[1].parent, model.nodes[1].transform.origin), (Some(0), Vec3::new(0.0, 3.0, 0.0)));
        let mesh = model.part(7).unwrap();
        let surface = &mesh.surfaces[0];
        assert_eq!(mesh.bounds.size, Vec3::new(1.0, 2.0, 1e-5));
        assert_eq!(model.points(surface)[2], Vec3::new(0.0, 2.0, 0.0));
        let normal = model.directions(surface)[2] - Vec3::new(1.0, 0.0, 0.0);
        assert!(normal.x.abs() + normal.y.abs() + normal.z.abs() < 1e-4, "{normal:?}");
        assert_eq!(model.colors(surface)[1], [5, 6, 7, 8]);
        assert_eq!(model.uvs(surface)[1], agentengine_core::Vec2::new(1.0, 1.5));
        assert_eq!(model.corners(surface.first_index, surface.indices), [0, 2, 1]);
    }

    #[test]
    fn faults_say_what_is_wrong() {
        let (text, data) = triangle();
        let cause = |text: &str, data: &[u8]| cook("kits/tri.gltf", text.as_bytes(), data).unwrap_err();
        assert!(cause(&text, &data[..100]).cause.contains("not one tri.bin of 100 bytes"));
        assert!(
            cause(&text.replace("108, \"componentType\"", "112, \"componentType\""), &data)
                .cause
                .contains("Tri: accessor 4 reaches past")
        );
        let mut far = data.clone();
        far[108] = 3;
        assert!(cause(&text, &far).cause.contains("triangles of its 3 vertices"));
        let skinned = cause(&text.replace("\"COLOR_0\"", "\"JOINTS_0\""), &data);
        assert_eq!((skinned.line, skinned.cause.contains("JOINTS_0")), (7, true), "{skinned}");
        assert!(cause(&text.replace("\"nodes\": [1]", "\"nodes\": [0]"), &data).cause.contains("in no scene"));
    }
}
