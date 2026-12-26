//! Reading models from glTF 2.0, the format they are kept in: `.gltf` with its files, or `.glb`.
//!
//! What the engine has no use for becomes a note in the model. Only what would make the picture wrong is
//! a fault. `extras` carry what glTF has no field for: part numbers, hidden nodes, levels of detail, sRGB
//! colours, and events of an animation.
mod materials;
mod motion;
mod reader;
mod source;
mod surfaces;

use crate::model::{Model, Node};
use crate::recipe::{Compress, TextureSettings};
use crate::texture::{self, Texture};
use agentengine_core::{Basis, Fault, Quat, Result, Transform3D, Vec3};
use reader::Reader;
use source::Document;
use std::borrow::Cow;
use std::cell::RefCell;
use surfaces::Streams;

/// A model and the images that were inside its file.
#[derive(Debug)]
pub struct Gltf {
    pub model: Model,
    /// By the path that the materials use for them: that of the model, `#` and their name.
    pub images: Vec<(String, Texture)>,
}

/// Read a model without cooking it. `name` is its asset path, and `file` gives the content of a file beside
/// it by its asset path, such as the `.bin` of a `.gltf`.
///
/// ```
/// # let bytes = br#"{"asset": {"version": "2.0"}, "nodes": [{"name": "hand"}]}"#;
/// let gltf = agentengine_assets::read_gltf("robot.gltf", bytes, |_| None)?;
/// assert_eq!(gltf.model.nodes[0].name, "hand");
/// # Ok::<_, agentengine_core::Fault>(())
/// ```
pub fn read_gltf(name: &str, bytes: &[u8], file: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Gltf> {
    let (model, images) = read(name, bytes, &file)?;
    let images = images.into_iter().map(|(path, bytes)| Ok((path, embedded_texture(&bytes, Compress::None)?)));
    Ok(Gltf { model, images: images.collect::<Result<_>>()? })
}

/// An image from inside a model, in blocks if they suit it. One with 16 bits per channel is rounded to 8.
pub(crate) fn embedded_texture(bytes: &[u8], compress: Compress) -> Result<Texture> {
    let settings = TextureSettings::default();
    let deep = image::load_from_memory(bytes).ok().filter(|i| i.color().bytes_per_pixel() > i.color().channel_count());
    let Some(deep) = deep else { return texture::cook("", bytes, &settings)?.compressed_if_good(compress) };
    let mut png = std::io::Cursor::new(Vec::new());
    let written = image::DynamicImage::from(deep.into_rgba8()).write_to(&mut png, image::ImageFormat::Png);
    written.map_err(|e| Fault::new(e.to_string()))?;
    texture::cook("", png.get_ref(), &settings)?.compressed_if_good(compress)
}

/// The JSON and the data of a `.glb` file, or the whole of a `.gltf` file.
fn split(bytes: &[u8]) -> Result<(&[u8], Option<&[u8]>)> {
    if !bytes.starts_with(b"glTF") {
        return Ok((bytes, None));
    }
    let broken = |what: &str| Fault::new(format!("a damaged .glb file: {what}")).fix("export the model again");
    let number = |at: usize| Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk::<4>()?));
    if number(4) != Some(2) {
        return Err(broken("it is not of version 2"));
    }
    let (mut at, mut json, mut data) = (12, None, None);
    while let (Some(size), Some(kind)) = (number(at), number(at + 4)) {
        let chunk = bytes[at + 8..].get(..size as usize).ok_or_else(|| broken("it ends early"))?;
        match kind {
            0x4E4F_534A => json = json.or(Some(chunk)),
            0x004E_4942 => data = data.or(Some(chunk)),
            _ => {}
        }
        at += 8 + size as usize;
    }
    Ok((json.ok_or_else(|| broken("it has no JSON"))?, data))
}

fn parse(text: &[u8]) -> Result<Document> {
    serde_json::from_slice(text)
        .map_err(|e| Fault::new(e.to_string()).at("", e.line() as u32).fix("export the model again, as glTF 2.0"))
}

/// The files with vertices that a `.gltf` file at the path `name` needs.
pub(crate) fn companions(name: &str, bytes: &[u8]) -> Vec<String> {
    #[derive(serde::Deserialize)]
    struct Buffers {
        #[serde(default)]
        buffers: Vec<source::Buffer>,
    }
    let list = serde_json::from_slice::<Buffers>(bytes).map_or_else(|_| Vec::new(), |found| found.buffers);
    let outside = list.into_iter().filter_map(|buffer| buffer.uri).filter(|uri| !uri.starts_with("data:"));
    outside.map(|uri| reader::beside(folder(name), &uri)).collect()
}

/// The part of a path up to its last `/`.
fn folder(name: &str) -> &str {
    name.rfind('/').map_or("", |at| &name[..=at])
}

/// What can be read, or is harmless to leave out.
const KNOWN: [&str; 7] = [
    "KHR_lights_punctual",
    "KHR_materials_emissive_strength",
    "KHR_materials_pbrSpecularGlossiness",
    "KHR_materials_unlit",
    "KHR_mesh_quantization",
    "KHR_texture_transform",
    "EXT_texture_webp",
];

/// The model, and the files of the images inside it by the path the materials use for them.
#[allow(clippy::type_complexity)]
pub(crate) fn read(
    name: &str,
    bytes: &[u8],
    file: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<(Model, Vec<(String, Vec<u8>)>)> {
    let (text, inside) = split(bytes)?;
    let document = parse(text)?;
    if let Some(name) = document.extensions_required.iter().find(|name| !KNOWN.contains(&&***name)) {
        return Err(if name.contains("compression") {
            surfaces::compressed(name)
        } else {
            Fault::new(format!("it cannot be shown without {name}, which is not read"))
                .fix("export it without that extension")
        });
    }
    let reader =
        Reader { buffers: buffers(name, &document, inside, file)?, document: &document, notes: RefCell::default() };
    for name in document.extensions_used.iter().filter(|name| !KNOWN.contains(&&***name)) {
        reader.note(format!("{name} is not read"));
    }

    let mut streams = Streams::default();
    let meshes = document
        .meshes
        .iter()
        .enumerate()
        .map(|(i, mesh)| {
            streams
                .add_mesh(&reader, i, mesh)
                .map_err(|fault| Fault { cause: format!("{}: {}", mesh.name, fault.cause), ..fault })
        })
        .collect::<Result<_>>()?;
    let mut images = materials::Images::new(&reader, name);
    let (materials, finishes) = materials::read(&reader, &mut images)?;
    let images = images.finish();
    let (nodes, places) = nodes(&reader)?;
    let mut model = Model { nodes, meshes, materials, finishes, ..Model::default() };
    model.skins = motion::skins(&reader, &places)?;
    model.lights = materials::lights(&reader, &places);
    motion::rest_weights(&document, &places, &mut streams);
    model.animations = motion::animations(&reader, &places, &mut streams)?;
    model.notes = reader.notes.into_inner();
    Ok((streams.finish(model)?, images))
}

fn buffers<'a>(
    name: &str,
    document: &Document,
    inside: Option<&'a [u8]>,
    file: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<Cow<'a, [u8]>>> {
    let own = |(i, buffer): (usize, &source::Buffer)| {
        let (data, path): (Cow<[u8]>, _) = match &buffer.uri {
            None if i == 0 && inside.is_some() => (inside.unwrap_or_default().into(), "its own data".to_owned()),
            None => return Err(Fault::new(format!("buffer {i} has no data")).fix("export the model again")),
            Some(uri) => {
                if let Some(data) = reader::embedded(uri) {
                    (data?.into(), "embedded data".to_owned())
                } else {
                    let path = reader::beside(folder(name), uri);
                    let data = file(&path).ok_or_else(|| {
                        Fault::new(format!("its data {path} is not there"))
                            .fix("put the file back, or export a .glb file")
                    })?;
                    (data.into(), path)
                }
            }
        };
        if data.len() < buffer.byte_length {
            let file = path.rsplit('/').next().unwrap_or(&path);
            let cause = format!("{file} has {} bytes instead of {}", data.len(), buffer.byte_length);
            return Err(Fault::new(cause).fix("export both files again"));
        }
        Ok(data)
    };
    document.buffers.iter().enumerate().map(own).collect()
}

/// The tree in the order parent, then children, and where each node of the file is in it.
fn nodes(reader: &Reader) -> Result<(Vec<Node>, Vec<Option<u32>>)> {
    let document = reader.document;
    let mut found: Vec<Node> = Vec::with_capacity(document.nodes.len());
    let mut places = vec![None; document.nodes.len()];
    let mut roots: Vec<usize> = document.scenes.iter().flat_map(|s| s.nodes.iter().copied()).collect();
    if document.scenes.is_empty() {
        let mut is_child = vec![false; document.nodes.len()];
        for child in document.nodes.iter().flat_map(|node| &node.children) {
            is_child.get_mut(*child).into_iter().for_each(|child| *child = true);
        }
        roots = (0..is_child.len()).filter(|i| !is_child[*i]).collect();
    }
    // A node may stand in several scenes.
    let mut seen = std::collections::BTreeSet::new();
    roots.retain(|root| seen.insert(*root));
    let mut todo: Vec<(usize, Option<u32>)> = roots.into_iter().rev().map(|i| (i, None)).collect();
    while let Some((index, parent)) = todo.pop() {
        let node = document.nodes.get(index).ok_or_else(|| Fault::new(format!("node {index} is missing")))?;
        if places[index].is_some() {
            return Err(Fault::new(format!("node {} has two parents", node.name)).fix("export the model again"));
        }
        places[index] = Some(found.len() as u32);
        todo.extend(node.children.iter().rev().map(|child| (*child, Some(found.len() as u32))));
        found.push(Node {
            name: node.name.clone(),
            id: node.extras.id,
            parent,
            transform: transform(node),
            visible: node.extras.visible.unwrap_or(true),
            mesh: node.mesh,
        });
    }
    let left: Vec<&str> =
        document.nodes.iter().zip(&places).filter(|(_, place)| place.is_none()).map(|(node, _)| &*node.name).collect();
    if !left.is_empty() {
        reader.note(format!("{} nodes are in no scene and left out: {}", left.len(), left.join(", ")));
    }
    Ok((found, places))
}

fn transform(node: &source::Node) -> Transform3D {
    if let Some(m) = node.matrix {
        let row = |i: usize| Vec3::new(m[i], m[4 + i], m[8 + i]);
        return Transform3D { basis: Basis { rows: [row(0), row(1), row(2)] }, origin: Vec3::new(m[12], m[13], m[14]) };
    }
    let mut transform = Transform3D::IDENTITY;
    if let Some([x, y, z, w]) = node.rotation {
        let turn = Quat { x, y, z, w };
        let size = x * x + y * y + z * z + w * w;
        if size.is_finite() && size > 1e-12 {
            transform.basis = Basis::from(turn.normalized());
        }
    }
    if let Some(scale) = node.scale {
        transform.basis = transform.basis.scaled_local(scale.into());
    }
    if let Some(at) = node.translation {
        transform.origin = at.into();
    }
    transform
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{Alpha, Asset, Interpolation, LightKind};

    /// A file with its `.bin` beside it.
    pub(crate) fn cook(name: &str, text: &[u8], data: &[u8]) -> Result<Model> {
        let beside = name.replace(".gltf", ".bin");
        read(name, text, &|path| (path == beside).then(|| data.to_vec())).map(|(model, _)| model)
    }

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

    /// Everything that the first version of this reader understood, in one file. What came out of it
    /// must stay the same to the bit.
    pub(crate) fn early_file() -> (String, Vec<u8>) {
        let mut data = Vec::new();
        let mut floats = |list: &[f32]| data.extend(list.iter().flat_map(|n| n.to_le_bytes()));
        floats(&[0.0, 0.0, 0.0, 1.0, 0.25, 0.0, 0.0, 2.0, 0.125, 1.5, 2.5, -0.75]);
        floats(&[0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.6, 0.0, -0.8, 0.48, 0.6, 0.64]);
        floats(&[1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, -1.0, 0.8, 0.0, 0.6, 1.0, -0.8, 0.0, 0.6, -1.0]);
        floats(&[0.0, 0.5, 1.0, 1.5, 2.0, 2.5, -3.0, 3.5]);
        floats(&[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]);
        data.extend(1..=16u8);
        data.extend([0, 1, 2, 2, 1, 3].iter().flat_map(|n: &u16| n.to_le_bytes()));
        data.extend([0, 1, 3].iter().flat_map(|n: &u32| n.to_le_bytes()));
        let text = r#"{
"asset": {"version": "2.0", "generator": "a tool"}, "scene": 0, "scenes": [{"nodes": [2, 0]}, {"nodes": [3]}],
"nodes": [
	{"name": "mount", "translation": [0.1, 3, 0]},
	{"name": "part", "mesh": 0, "extras": {"id": 7}},
	{"name": "", "children": [1], "matrix": [0, 0, -1, 0, 0, 2, 0, 0, 1, 0, 0, 0, 4, 5, 6, 1]},
	{"name": "far", "mesh": 1, "extras": {"visible": false}}
],
"meshes": [
	{"name": "Quad", "primitives": [
		{"attributes": {"POSITION": 0, "NORMAL": 1, "TANGENT": 2, "TEXCOORD_0": 3, "TEXCOORD_1": 4, "COLOR_0": 5}, "indices": 6, "material": 0,
		 "extras": {"lods": [{"edge": 0.25, "indices": 7}]}},
		{"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 3, "COLOR_0": 5}, "indices": 6, "material": 1}
	]},
	{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 3, "COLOR_0": 5}, "indices": 7, "material": 2}]}
],
"materials": [
	{"name": "hull", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0.3, "roughnessFactor": 0.7},
	 "normalTexture": {"index": 1, "scale": 0.5}, "extras": {"shader": "hull", "color": [0.1, 0.2, 0.3, 1], "glow": 2.5, "lens": 3}},
	{"name": "bump", "normalTexture": {"index": 1}},
	{}
],
"textures": [{"source": 1}, {"source": 0, "sampler": 4}], "images": [{"uri": "n.png"}, {"uri": "a/c.webp"}],
"accessors": [
	{"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [0, 0, -1], "max": [2, 3, 1]},
	{"bufferView": 0, "byteOffset": 48, "componentType": 5126, "count": 4, "type": "VEC3"},
	{"bufferView": 0, "byteOffset": 96, "componentType": 5126, "count": 4, "type": "VEC4"},
	{"bufferView": 0, "byteOffset": 160, "componentType": 5126, "count": 4, "type": "VEC2"},
	{"bufferView": 0, "byteOffset": 192, "componentType": 5126, "count": 4, "type": "VEC2"},
	{"bufferView": 1, "byteOffset": 0, "componentType": 5121, "normalized": true, "count": 4, "type": "VEC4"},
	{"bufferView": 2, "componentType": 5123, "count": 6, "type": "SCALAR"},
	{"bufferView": 2, "byteOffset": 12, "componentType": 5125, "count": 3, "type": "SCALAR"}
],
"bufferViews": [
	{"buffer": 0, "byteLength": 224}, {"buffer": 0, "byteOffset": 224, "byteLength": 16, "byteStride": 4},
	{"buffer": 0, "byteOffset": 240, "byteLength": 24}
],
"buffers": [{"uri": "early.bin", "byteLength": 264}]
}"#;
        (text.into(), data)
    }

    #[test]
    fn an_early_file_gives_the_same_model_to_the_bit() {
        let (text, data) = early_file();
        let model = cook("kits/early.gltf", text.as_bytes(), &data).unwrap();
        let header = serde_json::to_string(&model).unwrap();
        let hash = |bytes: &[u8]| blake3::hash(bytes).to_hex()[..16].to_owned();
        assert_eq!(hash(header.as_bytes()), "3f8d7bc4d4469767", "{header}");
        assert_eq!(hash(&model.data), "28cec8ae9597bac2");
    }

    #[test]
    fn faults_say_what_is_wrong() {
        let (text, data) = triangle();
        let cause = |text: &str, data: &[u8]| cook("kits/tri.gltf", text.as_bytes(), data).unwrap_err().cause;
        assert_eq!(cause(&text, &data[..100]), "tri.bin has 100 bytes instead of 114");
        let short = text.replace("108, \"componentType\"", "112, \"componentType\"");
        assert_eq!(cause(&short, &data), "Tri: accessor 4 reaches past the end of the data");
        let mut far = data.clone();
        far[108] = 3;
        assert!(cause(&text, &far).contains("triangles of its 3 vertices"));
        let packed = text.replace("\"scene\": 0,", "\"extensionsRequired\": [\"KHR_draco_mesh_compression\"],");
        assert!(cause(&packed, &data).contains("compressed with KHR_draco"));
        let fault = cook("tri.gltf", b"{\n\"nodes\": 3}", &[]).unwrap_err();
        assert_eq!(fault.line, 2, "{fault}");
        assert!(
            read("a.gltf", text.as_bytes(), &|_| None).unwrap_err().cause.contains("its data tri.bin is not there")
        );
    }

    fn png() -> Vec<u8> {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(1, 1, image::Rgba([10, 20, 30, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        png.into_inner()
    }

    /// Every feature that the first reader refused, once.
    fn modern_file() -> (String, Vec<u8>) {
        let mut data: Vec<u8> = Vec::new();
        let floats = |data: &mut Vec<u8>, list: &[f32]| data.extend(list.iter().flat_map(|n| n.to_le_bytes()));
        // 0: a quad as a strip, interleaved with joints and weights as bytes.
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            floats(&mut data, &[x, y, 0.0]);
            data.extend([0, 1, 0, 0, if y > 0.0 { 51 } else { 255 }, if y > 0.0 { 204 } else { 0 }, 0, 0]);
        }
        // 80: the inverse binds, the second one metre up.
        floats(&mut data, &[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
        floats(&mut data, &[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 1.0]);
        // 208: times, then two rotations as shorts, then weights for a cubic channel.
        floats(&mut data, &[0.0, 0.5]);
        data.extend([0i16, 0, 0, 32767, 0, 0, 32767, 0].iter().flat_map(|n| n.to_le_bytes()));
        floats(&mut data, &[0.0, 0.25, 0.0, 0.0, 1.0, 0.0]);
        // 256: a sparse target: vertex 3 moves.
        data.extend([3, 0, 0, 0]);
        floats(&mut data, &[0.0, 0.0, 2.0]);
        // 272: linear colours.
        floats(&mut data, &[1.0, 0.0, 0.214_041_14].repeat(4));
        let image = png();
        let text = format!(
            r#"{{"asset": {{"version": "2.0"}}, "scenes": [{{"nodes": [0, 1]}}], "extensionsUsed": ["KHR_materials_unlit", "KHR_materials_clearcoat"],
"nodes": [
    {{"name": "body", "mesh": 0, "skin": 0, "extras": {{"id": "text", "mood": 3}}}},
    {{"name": "hip", "children": [2], "translation": [0, 0, 0], "camera": 0}},
    {{"name": "head", "translation": [0, 1, 0], "rotation": [0, 0.70710678, 0, 0.70710678], "scale": [2, 2, 2],
      "extensions": {{"KHR_lights_punctual": {{"light": 0}}}}}},
    {{"name": "stray"}}],
"extensions": {{"KHR_lights_punctual": {{"lights": [{{"type": "spot", "intensity": 5, "spot": {{"outerConeAngle": 0.5}}}}]}}}},
"skins": [{{"joints": [1, 2], "inverseBindMatrices": 3}}],
"meshes": [{{"name": "Quad", "extras": {{"targetNames": ["smile"]}}, "weights": [0.25], "primitives": [
    {{"mode": 5, "attributes": {{"POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2, "COLOR_0": 8, "_TEMPERATURE": 0}}, "targets": [{{"POSITION": 7}}], "material": 0}},
    {{"mode": 1, "attributes": {{"POSITION": 0}}}}]}}],
"materials": [{{"name": "skin", "doubleSided": true, "alphaMode": "MASK", "emissiveFactor": [0, 1, 0],
    "pbrMetallicRoughness": {{"baseColorFactor": [0.214041144, 1, 1, 0.5], "baseColorTexture": {{"index": 0, "extensions": {{"KHR_texture_transform": {{"scale": [2, 2]}}}}}}}},
    "extensions": {{"KHR_materials_unlit": {{}}, "KHR_materials_emissive_strength": {{"emissiveStrength": 4}}}}}}],
"textures": [{{"source": 0}}], "images": [{{"name": "a/b", "bufferView": 5, "mimeType": "image/png"}}],
"animations": [{{"name": "nod", "extras": {{"events": [{{"time": 0.2, "name": "blink"}}]}},
    "channels": [{{"sampler": 0, "target": {{"node": 2, "path": "rotation"}}}}, {{"sampler": 1, "target": {{"node": 0, "path": "weights"}}}},
        {{"sampler": 0, "target": {{"path": "pointer"}}}}],
    "samplers": [{{"input": 4, "output": 5}}, {{"input": 4, "output": 6, "interpolation": "CUBICSPLINE"}}]}}],
"accessors": [
    {{"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3"}},
    {{"bufferView": 0, "byteOffset": 12, "componentType": 5121, "count": 4, "type": "VEC4"}},
    {{"bufferView": 0, "byteOffset": 16, "componentType": 5121, "normalized": true, "count": 4, "type": "VEC4"}},
    {{"bufferView": 1, "componentType": 5126, "count": 2, "type": "MAT4"}},
    {{"bufferView": 2, "componentType": 5126, "count": 2, "type": "SCALAR"}},
    {{"bufferView": 2, "byteOffset": 8, "componentType": 5122, "normalized": true, "count": 2, "type": "VEC4"}},
    {{"bufferView": 2, "byteOffset": 24, "componentType": 5126, "count": 6, "type": "SCALAR"}},
    {{"componentType": 5126, "count": 4, "type": "VEC3", "sparse": {{"count": 1,
        "indices": {{"bufferView": 3, "componentType": 5121}}, "values": {{"bufferView": 3, "byteOffset": 4}}}}}},
    {{"bufferView": 4, "componentType": 5126, "count": 4, "type": "VEC3"}}],
"bufferViews": [
    {{"buffer": 0, "byteLength": 80, "byteStride": 20}}, {{"buffer": 0, "byteOffset": 80, "byteLength": 128}},
    {{"buffer": 0, "byteOffset": 208, "byteLength": 48}}, {{"buffer": 0, "byteOffset": 256, "byteLength": 16}},
    {{"buffer": 0, "byteOffset": 272, "byteLength": 48}}, {{"buffer": 0, "byteOffset": 320, "byteLength": {}}}],
"buffers": [{{"byteLength": {}}}]}}"#,
            image.len(),
            320 + image.len()
        );
        data.extend(image);
        (text, data)
    }

    /// The two as one `.glb` file.
    pub(crate) fn glb(text: &str, data: &[u8]) -> Vec<u8> {
        let mut text = text.as_bytes().to_vec();
        text.resize(text.len().next_multiple_of(4), b' ');
        let mut data = data.to_vec();
        data.resize(data.len().next_multiple_of(4), 0);
        let mut out = b"glTF".to_vec();
        let number = |n: usize| (n as u32).to_le_bytes();
        out.extend([number(2), number(28 + text.len() + data.len()), number(text.len())].as_flattened());
        out.extend(b"JSON");
        out.extend(text);
        out.extend(number(data.len()));
        out.extend(b"BIN\0");
        out.extend(data);
        out
    }

    #[test]
    fn reads_figures_from_one_file() {
        let (text, data) = modern_file();
        let Gltf { model, images } = read_gltf("kits/man.glb", &glb(&text, &data), |_| None).unwrap();
        assert_eq!(
            model.notes,
            [
                "KHR_materials_clearcoat is not read",
                "Quad has points or lines, which are left out",
                "1 nodes are in no scene and left out: stray",
                "animation nod moves something other than a node, which is left out"
            ]
        );
        // Two faces of the strip, clockwise, each with corners of its own because there are no normals.
        let surface = &model.meshes[0].surfaces[0];
        let points = model.points(surface);
        assert_eq!((surface.vertices, points[1], points[2]), (6, Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0)));
        assert!(model.directions(surface).iter().all(|n| (n.z - 1.0).abs() < 1e-4));
        assert_eq!(model.colors(surface)[0], [255, 0, 128, 255]);
        // The strongest joint comes first.
        let bends = model.influences(surface);
        assert_eq!(bends[0], ([0; 4], [1.0, 0.0, 0.0, 0.0]));
        assert_eq!((bends[1].0, bends[1].1.iter().sum::<f32>()), ([1, 0, 0, 0], 1.0));
        assert!((bends[1].1[0] - 0.8).abs() < 1e-4);

        let head = &model.nodes[2];
        assert_eq!((&*head.name, head.parent, model.nodes[0].id), ("head", Some(1), None));
        assert!((head.transform * Vec3::new(1.0, 0.0, 0.0) - Vec3::new(0.0, 1.0, -2.0)).length() < 1e-5);
        assert_eq!((&model.skins[0].joints[..], &model.skins[0].nodes[..]), (&[1, 2][..], &[0][..]));
        assert_eq!(model.joints().iter().map(|j| j.node).collect::<Vec<_>>(), [1, 2, 0]);
        assert_eq!((model.joints()[1].inverse_bind.origin.y, model.joints_of(0)), (-1.0, (Some(0), 2)));

        let morph = model.morph(0).unwrap();
        assert_eq!((&morph.names[..], &morph.weights[..]), (&["smile".to_owned()][..], &[0.25][..]));
        let moved: Vec<f32> = model.morph_offsets(morph, 0, 0).iter().map(|(at, _)| at.z).collect();
        assert_eq!(moved.iter().sum::<f32>(), 2.0);

        let (nod, keys) = (&model.animations[0], model.keys());
        assert_eq!((nod.length, nod.channels.len(), &*nod.events[0].name), (0.5, 2, "blink"));
        let turn = nod.channels[0];
        assert_eq!(keys[turn.values as usize..][..8], [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
        assert_eq!((nod.channels[1].interpolation, nod.channels[1].times), (Interpolation::Cubic, turn.times));

        let (material, finish) = (&model.materials[0], &model.finishes[0]);
        assert_eq!(material.image.as_deref(), Some("kits/man.glb#a_b"));
        assert_eq!((images[0].0.as_str(), images[0].1.level(0, 0)), ("kits/man.glb#a_b", &[10, 20, 30, 255][..]));
        assert!((material.color.r - 0.5).abs() < 1e-3 && material.color.a == 0.5);
        assert_eq!((finish.alpha, finish.double_sided, finish.unlit), (Alpha::Mask(0.5), true, true));
        assert_eq!((finish.emission, finish.uv.unwrap().scale), (Some([0.0, 4.0, 0.0]), [2.0; 2]));
        assert_eq!((model.lights[0].node, model.lights[0].kind), (2, LightKind::Spot(0.0, 0.5)));
        // All of it survives cooking.
        assert_eq!(Model::decode("", &model.clone().encode().unwrap()).unwrap(), model);
    }

    #[test]
    fn embedded_and_neighbouring_files_are_the_same() {
        let (text, data) = triangle();
        let beside = cook("kits/tri.gltf", text.as_bytes(), &data).unwrap();
        assert_eq!(
            read_gltf("kits/tri.glb", &glb(&text.replace("\"uri\": \"tri.bin\", ", ""), &data), |_| None)
                .unwrap()
                .model,
            beside
        );
        // `AAAA` is three zeros. The first float of the file is one too.
        assert_eq!(reader::embedded("data:text/plain;base64,TWFu TWE=").unwrap().unwrap(), b"ManMa");
        assert!(reader::embedded("data:text/plain;base64,?").unwrap().is_err());
        assert_eq!(reader::beside("kits/ships/", "../my%20files/./a.png"), "kits/my files/a.png");
        assert_eq!(
            companions("kits/a.gltf", br#"{"buffers": [{"uri": "x.bin", "byteLength": 1}, {"byteLength": 2}]}"#),
            ["kits/x.bin"]
        );
    }

    #[test]
    fn missing_tangents_follow_the_texture() {
        let (text, data) = early_file();
        let model = cook("kits/early.gltf", text.as_bytes(), &data).unwrap();
        let (stored, computed) = (&model.meshes[0].surfaces[0], &model.meshes[0].surfaces[1]);
        assert!((model.tangents_of(stored)[1][3] + 1.0).abs() < 1e-6, "the sign of the file");
        for (tangent, normal) in model.tangents_of(computed).iter().zip(model.directions(computed)) {
            let t = Vec3::new(tangent[0], tangent[1], tangent[2]);
            assert!(t.dot(normal).abs() < 1e-4 && (t.length() - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn no_file_makes_it_panic() {
        let (text, data) = modern_file();
        let whole = glb(&text, &data);
        let mut random = 7u32;
        for round in 0..3000 {
            let mut file = whole.clone();
            for _ in 0..1 + round % 3 {
                random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = (random >> 8) as usize % file.len();
                // Digits hurt more than letters.
                file[at] = if round % 2 == 0 { b'0' + (random >> 4) as u8 % 10 } else { (random >> 3) as u8 };
            }
            let _ = read_gltf("man.glb", &file, |_| None);
            let _ = read_gltf("man.glb", &whole[..(random >> 8) as usize % whole.len()], |_| None);
        }
    }
}
