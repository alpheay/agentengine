//! Writes a `.glb` file with as few bytes as the format allows.
use crate::body::{Bone, Shape, Vertex};
use crate::motion::{Motion, Ways};
use crate::picture::Picture;
use agentengine_assets::{Alpha, Finish, Material};
use agentengine_core::Transform3D;
use serde_json::{Map, Value, json};

/// Everything that one file holds.
#[derive(Default)]
pub struct Content<'a> {
    pub bones: &'a [Bone],
    pub shapes: &'a [Shape],
    /// The materials that the shapes count, with the pictures that they name.
    pub materials: Vec<(Material, Finish)>,
    pub pictures: Vec<Picture>,
    pub motions: &'a [Motion],
    /// Where the picture is, if it is not inside, as the model has to name it.
    pub share: Option<String>,
}

/// The binary half of a file.
#[derive(Default)]
struct Store {
    data: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Store {
    /// A view for the bytes, and for each row of a vertex `stride` bytes.
    fn view(&mut self, bytes: &[u8], stride: Option<usize>) -> usize {
        self.data.resize(self.data.len().next_multiple_of(4), 0);
        let mut view = json!({"buffer": 0, "byteOffset": self.data.len(), "byteLength": bytes.len()});
        if let Some(stride) = stride {
            view["byteStride"] = stride.into();
        }
        self.data.extend(bytes);
        self.views.push(view);
        self.views.len() - 1
    }

    fn accessor(&mut self, view: usize, count: usize, rest: Value) -> usize {
        let mut accessor = rest;
        accessor["bufferView"] = view.into();
        accessor["count"] = count.into();
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn column(&mut self, bytes: &[u8], stride: usize, rest: Value) -> usize {
        let view = self.view(bytes, Some(stride));
        self.accessor(view, bytes.len() / stride, rest)
    }
}

fn floats(list: impl IntoIterator<Item = f32>) -> Vec<u8> {
    list.into_iter().flat_map(f32::to_le_bytes).collect()
}

fn short(n: f32) -> [u8; 2] {
    ((n.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()
}

/// With the digits that a number of 32 bits has, and not those of 64.
fn brief(n: f32) -> Value {
    n.to_string().parse::<f64>().map_or(Value::Null, Value::from)
}

fn briefs(list: &[f32]) -> Value {
    list.iter().copied().map(brief).collect()
}

pub fn write(content: &Content) -> Vec<u8> {
    let mut store = Store::default();
    let mut nodes: Vec<Value> = content.bones.iter().enumerate().map(|(i, bone)| node(content, i, bone)).collect();
    let mut top: Vec<usize> = (0..nodes.len()).filter(|bone| content.bones[*bone].parent.is_none()).collect();
    let (mut meshes, mut skins) = (Vec::new(), Vec::new());
    for shape in content.shapes {
        let surfaces: Vec<Value> =
            shape.surfaces.iter().map(|s| surface(&mut store, &s.vertices, &s.corners, s.material, shape)).collect();
        meshes.push(json!({"name": shape.name, "primitives": surfaces}));
        let mesh = meshes.len() - 1;
        if let Some(bone) = shape.bone {
            nodes[bone]["mesh"] = mesh.into();
            continue;
        }
        let mut own = json!({"name": shape.name, "mesh": mesh});
        if !shape.joints.is_empty() {
            let binds = floats(shape.joints.iter().flat_map(|(_, bind)| matrix(bind)));
            let view = store.view(&binds, None);
            let binds = store.accessor(view, shape.joints.len(), json!({"componentType": 5126, "type": "MAT4"}));
            let joints: Vec<usize> = shape.joints.iter().map(|(bone, _)| *bone).collect();
            skins.push(json!({"name": shape.name, "joints": joints, "inverseBindMatrices": binds}));
            own["skin"] = (skins.len() - 1).into();
        }
        nodes.push(own);
        top.push(nodes.len() - 1);
    }
    let animations = animations(&mut store, content.motions);

    let mut document = Map::new();
    document.insert("asset".into(), json!({"version": "2.0", "generator": "Agent Engine tidy"}));
    document.insert("scene".into(), 0.into());
    document.insert("scenes".into(), json!([{"nodes": top}]));
    let mut used = Vec::new();
    if content.shapes.iter().any(|shape| !shape.surfaces.is_empty()) {
        used.push("KHR_mesh_quantization");
    }
    let materials: Vec<Value> = content.materials.iter().map(|(m, f)| material(content, m, f, &mut used)).collect();
    let mut textures = Vec::new();
    let mut images = Vec::new();
    for (i, picture) in content.pictures.iter().enumerate() {
        images.push(match &content.share {
            Some(uri) => json!({"name": picture.name, "uri": uri}),
            None => {
                let view = store.view(&picture.bytes, None);
                json!({"name": picture.name, "mimeType": picture.mime, "bufferView": view})
            }
        });
        textures.push(if picture.mime == "image/webp" {
            used.push("EXT_texture_webp");
            json!({"extensions": {"EXT_texture_webp": {"source": i}}})
        } else {
            json!({"source": i})
        });
    }
    used.sort_unstable();
    used.dedup();
    let lists = [
        ("nodes", nodes),
        ("meshes", meshes),
        ("skins", skins),
        ("materials", materials),
        ("textures", textures),
        ("images", images),
        ("animations", animations),
        ("accessors", std::mem::take(&mut store.accessors)),
        ("bufferViews", std::mem::take(&mut store.views)),
    ];
    // An empty list is not allowed.
    for (name, list) in lists.into_iter().filter(|(_, list)| !list.is_empty()) {
        document.insert(name.into(), list.into());
    }
    if !used.is_empty() {
        document.insert("extensionsUsed".into(), json!(used));
        document.insert("extensionsRequired".into(), json!(used));
    }
    store.data.resize(store.data.len().next_multiple_of(4), 0);
    if !store.data.is_empty() {
        document.insert("buffers".into(), json!([{"byteLength": store.data.len()}]));
    }
    let mut text = Value::from(document).to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let number = |n: usize| (n as u32).to_le_bytes();
    let whole = 28 + text.len() + store.data.len();
    let head = [number(2), number(whole), number(text.len())];
    [b"glTF", head.as_flattened(), b"JSON", &text, &number(store.data.len()), b"BIN\0", &store.data].concat()
}

/// Without what is the default anyway.
fn node(content: &Content, i: usize, bone: &Bone) -> Value {
    let mut node = json!({"name": bone.name});
    let (p, q, s) = (bone.rest.position, bone.rest.rotation, bone.rest.scale);
    if p.length() > 0.0 {
        node["translation"] = briefs(&[p.x, p.y, p.z]);
    }
    if q.w.abs() < 1.0 {
        node["rotation"] = briefs(&[q.x, q.y, q.z, q.w]);
    }
    if [s.x, s.y, s.z] != [1.0; 3] {
        node["scale"] = briefs(&[s.x, s.y, s.z]);
    }
    let children: Vec<usize> = (i + 1..content.bones.len()).filter(|k| content.bones[*k].parent == Some(i)).collect();
    if !children.is_empty() {
        node["children"] = children.into();
    }
    node
}

/// Column by column, as glTF has it.
fn matrix(m: &Transform3D) -> [f32; 16] {
    let [a, b, c] = m.basis.rows;
    let o = m.origin;
    [a.x, b.x, c.x, 0.0, a.y, b.y, c.y, 0.0, a.z, b.z, c.z, 0.0, o.x, o.y, o.z, 1.0]
}

fn surface(store: &mut Store, vertices: &[Vertex], corners: &[u32], material: Option<usize>, shape: &Shape) -> Value {
    let mut attributes = Map::new();
    let points = floats(vertices.iter().flat_map(|v| [v.point.x, v.point.y, v.point.z]));
    let limit = |pick: fn(f32, f32) -> f32| {
        let first = vertices.first().map_or([0.0; 3], |v| [v.point.x, v.point.y, v.point.z]);
        vertices.iter().fold(first, |a, v| [pick(a[0], v.point.x), pick(a[1], v.point.y), pick(a[2], v.point.z)])
    };
    let (low, high) = (limit(f32::min), limit(f32::max));
    let kind = json!({"componentType": 5126, "type": "VEC3", "min": briefs(&low), "max": briefs(&high)});
    attributes.insert("POSITION".into(), store.column(&points, 12, kind).into());
    let normals: Vec<u8> = vertices
        .iter()
        .flat_map(|v| [short(v.normal.x), short(v.normal.y), short(v.normal.z), [0; 2]])
        .flatten()
        .collect();
    let kind = json!({"componentType": 5122, "normalized": true, "type": "VEC3"});
    attributes.insert("NORMAL".into(), store.column(&normals, 8, kind).into());
    if vertices.iter().any(|v| v.uv != [0.0; 2]) {
        // 16 bits are a sixteenth of a texel in a picture of 4096. What repeats needs more.
        let inside = vertices.iter().flat_map(|v| v.uv).all(|n| (0.0..=1.0).contains(&n));
        let at = if inside {
            let uvs: Vec<u8> =
                vertices.iter().flat_map(|v| v.uv).flat_map(|n| ((n * 65535.0).round() as u16).to_le_bytes()).collect();
            store.column(&uvs, 4, json!({"componentType": 5123, "normalized": true, "type": "VEC2"}))
        } else {
            store.column(&floats(vertices.iter().flat_map(|v| v.uv)), 8, json!({"componentType": 5126, "type": "VEC2"}))
        };
        attributes.insert("TEXCOORD_0".into(), at.into());
    }
    if vertices.iter().any(|v| v.color != [255; 4]) {
        let colors: Vec<u8> = vertices.iter().flat_map(|v| v.color).collect();
        let kind = json!({"componentType": 5121, "normalized": true, "type": "VEC4"});
        attributes.insert("COLOR_0".into(), store.column(&colors, 4, kind).into());
    }
    if !shape.joints.is_empty() {
        let joints: Vec<u8> = vertices.iter().flat_map(|v| v.joints.map(|(joint, _)| joint as u8)).collect();
        let kind = json!({"componentType": 5121, "type": "VEC4"});
        // A file with more than 256 bones in one skin is rare, and pays with two more bytes for each.
        let at = if shape.joints.len() <= 256 {
            store.column(&joints, 4, kind)
        } else {
            let joints: Vec<u8> =
                vertices.iter().flat_map(|v| v.joints).flat_map(|(joint, _)| (joint as u16).to_le_bytes()).collect();
            store.column(&joints, 8, json!({"componentType": 5123, "type": "VEC4"}))
        };
        attributes.insert("JOINTS_0".into(), at.into());
        let weights: Vec<u8> = vertices.iter().flat_map(|v| shares(v.joints.map(|(_, weight)| weight))).collect();
        let kind = json!({"componentType": 5121, "normalized": true, "type": "VEC4"});
        attributes.insert("WEIGHTS_0".into(), store.column(&weights, 4, kind).into());
    }
    let wide = vertices.len() > 1 << 16;
    let bytes: Vec<u8> = if wide {
        corners.iter().flat_map(|c| c.to_le_bytes()).collect()
    } else {
        corners.iter().flat_map(|c| (*c as u16).to_le_bytes()).collect()
    };
    let view = store.view(&bytes, None);
    let kind = json!({"componentType": if wide { 5125 } else { 5123 }, "type": "SCALAR"});
    let mut surface = json!({"attributes": attributes, "indices": store.accessor(view, corners.len(), kind)});
    if let Some(material) = material {
        surface["material"] = material.into();
    }
    surface
}

/// Weights in 8 bits that add up to exactly 255: what is lost by rounding goes to those that lose the most.
fn shares(weights: [f32; 4]) -> [u8; 4] {
    let sum: f32 = weights.iter().sum();
    let exact = weights.map(|w| if sum > 0.0 { w / sum * 255.0 } else { 0.0 });
    let mut bytes = exact.map(|w| w.floor() as u8);
    let mut order = [0, 1, 2, 3];
    order.sort_by(|a, b| (exact[*b] - exact[*b].floor()).total_cmp(&(exact[*a] - exact[*a].floor())));
    let lost = 255 - bytes.iter().map(|b| i32::from(*b)).sum::<i32>();
    order.into_iter().take(lost.max(0) as usize).for_each(|i| bytes[i] += 1);
    bytes
}

fn animations(store: &mut Store, motions: &[Motion]) -> Vec<Value> {
    // One view for all numbers of a kind, since every view has a price of its own.
    let (mut times, mut turns, mut ways) = (Vec::new(), Vec::new(), Vec::new());
    let mut made = Vec::new();
    let first = store.views.len();
    for motion in motions {
        let (mut channels, mut samplers) = (Vec::new(), Vec::new());
        for group in &motion.groups {
            let last = group.times.last().copied().unwrap_or(0.0);
            let kind = json!({"byteOffset": times.len(), "componentType": 5126, "type": "SCALAR",
                "min": [brief(group.times.first().copied().unwrap_or(0.0))], "max": [brief(last)]});
            let input = store.accessor(first, group.times.len(), kind);
            times.extend(floats(group.times.iter().copied()));
            for track in &group.tracks {
                let (path, output) = match &track.ways {
                    Ways::Turns(list) => {
                        let kind = json!({"byteOffset": turns.len(), "componentType": 5122, "normalized": true,
                            "type": "VEC4"});
                        turns.extend(list.iter().flat_map(|q| [q.x, q.y, q.z, q.w].map(short)).flatten());
                        ("rotation", store.accessor(first + 1, list.len(), kind))
                    }
                    Ways::Places(list) | Ways::Sizes(list) => {
                        let kind = json!({"byteOffset": ways.len(), "componentType": 5126, "type": "VEC3"});
                        ways.extend(floats(list.iter().flat_map(|v| [v.x, v.y, v.z])));
                        let path = if matches!(track.ways, Ways::Sizes(_)) { "scale" } else { "translation" };
                        (path, store.accessor(first + 2, list.len(), kind))
                    }
                };
                channels.push(json!({"sampler": samplers.len(), "target": {"node": track.bone, "path": path}}));
                samplers.push(json!({"input": input, "output": output}));
            }
        }
        let mut one = json!({"name": motion.name, "channels": channels, "samplers": samplers});
        if !motion.events.is_empty() {
            let events: Vec<Value> =
                motion.events.iter().map(|(t, name)| json!({"time": brief(*t), "name": name})).collect();
            one["extras"] = json!({"events": events});
        }
        made.push(one);
    }
    if !made.is_empty() {
        // The numbers of the views are in use already, so none may be missing.
        for bytes in [&mut times, &mut turns, &mut ways] {
            if bytes.is_empty() {
                bytes.resize(4, 0);
            }
            store.view(bytes, None);
        }
    }
    made
}

fn material(content: &Content, m: &Material, f: &Finish, used: &mut Vec<&str>) -> Value {
    let texture = |path: &str| content.pictures.iter().position(|p| p.path == path).map(|i| json!({"index": i}));
    let texture = |path: Option<&String>| {
        let mut texture = texture(path?)?;
        if let Some(uv) = f.uv {
            texture["extensions"] =
                json!({"KHR_texture_transform": {"offset": uv.offset, "rotation": uv.rotation, "scale": uv.scale}});
        }
        Some(texture)
    };
    if f.uv.is_some() {
        used.push("KHR_texture_transform");
    }
    let c = m.color.srgb_to_linear();
    let mut pbr = json!({"metallicFactor": brief(m.metallic), "roughnessFactor": brief(m.roughness)});
    if [c.r, c.g, c.b, c.a] != [1.0; 4] {
        pbr["baseColorFactor"] = briefs(&[c.r, c.g, c.b, c.a]);
    }
    let set = |to: &mut Value, key: &str, texture: Option<Value>| {
        if let Some(texture) = texture {
            to[key] = texture;
        }
    };
    set(&mut pbr, "baseColorTexture", texture(m.image.as_ref()));
    set(&mut pbr, "metallicRoughnessTexture", texture(f.metallic_roughness_image.as_ref()));
    let mut out = json!({"name": m.name, "pbrMetallicRoughness": pbr});
    if let Some((path, scale)) = &m.normal_map {
        let mut texture = texture(Some(path));
        texture.iter_mut().for_each(|texture| texture["scale"] = (*scale).into());
        set(&mut out, "normalTexture", texture);
    }
    if let Some((path, strength)) = f.occlusion_image.as_ref().filter(|_| !f.occlusion_uv2) {
        let mut texture = texture(Some(path));
        texture.iter_mut().for_each(|texture| texture["strength"] = (*strength).into());
        set(&mut out, "occlusionTexture", texture);
    }
    if let Some(emission) = f.emission {
        // Numbers above 1 need an extension.
        let strength = emission.iter().copied().fold(1.0, f32::max);
        out["emissiveFactor"] = json!(emission.map(|c| c / strength));
        set(&mut out, "emissiveTexture", texture(f.emission_image.as_ref()));
        if strength > 1.0 {
            used.push("KHR_materials_emissive_strength");
            out["extensions"]["KHR_materials_emissive_strength"] = json!({"emissiveStrength": strength});
        }
    }
    match f.alpha {
        Alpha::Opaque => {}
        Alpha::Mask(edge) => (out["alphaMode"], out["alphaCutoff"]) = ("MASK".into(), edge.into()),
        Alpha::Blend => out["alphaMode"] = "BLEND".into(),
    }
    if f.double_sided {
        out["doubleSided"] = true.into();
    }
    if f.unlit {
        used.push("KHR_materials_unlit");
        out["extensions"]["KHR_materials_unlit"] = json!({});
    }
    let mut extras = Map::new();
    if m.glow > 0.0 {
        extras.insert("glow".into(), m.glow.into());
    }
    if let Some(shader) = &m.shader {
        extras.insert("shader".into(), shader.clone().into());
    }
    if !extras.is_empty() {
        out["extras"] = extras.into();
    }
    out
}

#[test]
fn weights_add_up() {
    for weights in [[1.0, 0.0, 0.0, 0.0], [0.4, 0.3, 0.2, 0.1], [0.333, 0.333, 0.333, 0.0], [0.26, 0.25, 0.25, 0.24]] {
        assert_eq!(shares(weights).iter().map(|b| u32::from(*b)).sum::<u32>(), 255, "{weights:?}");
    }
}
