//! Writes the figure as a `.glb` file.
use super::body::{BONES, MATERIALS, Part};
use super::motion::Movement;
use agentengine_core::Vec3;
use serde_json::{Value, json};

/// Collects the binary half of a file, with an accessor for each piece.
#[derive(Default)]
struct Store {
    data: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Store {
    fn add(&mut self, bytes: &[u8], count: usize, accessor: Value) -> usize {
        self.data.resize(self.data.len().next_multiple_of(4), 0);
        self.views.push(json!({"buffer": 0, "byteOffset": self.data.len(), "byteLength": bytes.len()}));
        self.data.extend(bytes);
        let mut accessor = accessor;
        accessor["bufferView"] = (self.views.len() - 1).into();
        accessor["count"] = count.into();
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn floats(&mut self, list: &[f32], shape: &str, width: usize) -> usize {
        let bytes: Vec<u8> = list.iter().flat_map(|n| n.to_le_bytes()).collect();
        let rows = list.chunks_exact(width);
        let limit = |pick: fn(f32, f32) -> f32| {
            rows.clone().fold(list[..width].to_vec(), |a, b| a.iter().zip(b).map(|(a, b)| pick(*a, *b)).collect())
        };
        let (low, high) = (limit(f32::min), limit(f32::max));
        self.add(&bytes, list.len() / width, json!({"componentType": 5126, "type": shape, "min": low, "max": high}))
    }

    /// Turns with 16 bits per number, which is a hundredth of a degree.
    fn turns(&mut self, list: &[f32]) -> usize {
        let bytes: Vec<u8> = list.iter().flat_map(|n| ((n * 32767.0).round() as i16).to_le_bytes()).collect();
        self.add(&bytes, list.len() / 4, json!({"componentType": 5122, "normalized": true, "type": "VEC4"}))
    }
}

/// `movements` can be empty.
pub fn write(parts: &[Part], movements: &[Movement]) -> Vec<u8> {
    let mut store = Store::default();
    let primitives: Vec<Value> = parts.iter().map(|part| primitive(&mut store, part)).collect();
    let binds: Vec<f32> = BONES
        .iter()
        .flat_map(|(_, _, [x, y, z])| [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -x, -y, -z, 1.0])
        .collect();
    let binds = store.floats(&binds, "MAT4", 16);
    let mut nodes: Vec<Value> = BONES
        .iter()
        .enumerate()
        .map(|(i, (name, parent, place))| {
            let above = parent.map_or([0.0; 3], |parent| BONES[parent].2);
            let own: [f32; 3] = std::array::from_fn(|k| place[k] - above[k]);
            let children: Vec<usize> = (0..BONES.len()).filter(|child| BONES[*child].1 == Some(i)).collect();
            if children.is_empty() {
                json!({"name": name, "translation": own})
            } else {
                json!({"name": name, "translation": own, "children": children})
            }
        })
        .collect();
    nodes.push(json!({"name": "mannequin", "mesh": 0, "skin": 0}));
    let materials: Vec<Value> = MATERIALS
        .iter()
        .map(|(name, [r, g, b], roughness, glow)| {
            json!({"name": name, "emissiveFactor": glow, "pbrMetallicRoughness":
                {"baseColorFactor": [r, g, b, 1.0], "metallicFactor": 0.0, "roughnessFactor": roughness}})
        })
        .collect();
    let animations: Vec<Value> = movements.iter().map(|movement| animation(&mut store, movement)).collect();
    let mut document = json!({
        "asset": {"version": "2.0", "generator": "Agent Engine"},
        "scene": 0,
        "scenes": [{"nodes": [0, BONES.len()]}],
        "nodes": nodes,
        "meshes": [{"name": "mannequin", "primitives": primitives}],
        "skins": [{"name": "mannequin", "joints": (0..BONES.len()).collect::<Vec<_>>(), "inverseBindMatrices": binds}],
        "materials": materials,
        "accessors": store.accessors,
        "bufferViews": store.views,
        "buffers": [{"byteLength": store.data.len()}],
    });
    if !animations.is_empty() {
        document["animations"] = animations.into();
    }
    let mut text = document.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    store.data.resize(store.data.len().next_multiple_of(4), 0);
    let number = |n: usize| (n as u32).to_le_bytes();
    let head = [number(2), number(28 + text.len() + store.data.len()), number(text.len())];
    [b"glTF", head.as_flattened(), b"JSON", &text, &number(store.data.len()), b"BIN\0", &store.data].concat()
}

fn primitive(store: &mut Store, part: &Part) -> Value {
    let count = part.points.len();
    let flat = |list: &[Vec3]| list.iter().flat_map(|v| [v.x, v.y, v.z]).collect::<Vec<f32>>();
    let points = store.floats(&flat(&part.points), "VEC3", 3);
    let short = |n: f32| ((n * 32767.0).round() as i16).to_le_bytes();
    let normals: Vec<u8> =
        part.normals.iter().flat_map(|n| [short(n.x), short(n.y), short(n.z), [0; 2]]).flatten().collect();
    let normals = store.add(&normals, count, json!({"componentType": 5122, "normalized": true, "type": "VEC3"}));
    store.views.last_mut().expect("the normals")["byteStride"] = 8.into();
    let joints: Vec<u8> = part.weights.iter().flat_map(|list| list.map(|(bone, _)| bone as u8)).collect();
    let joints = store.add(&joints, count, json!({"componentType": 5121, "type": "VEC4"}));
    let weights: Vec<u8> = part
        .weights
        .iter()
        .flat_map(|list| {
            let mut bytes = list.map(|(_, weight)| (weight * 255.0).round() as u8);
            bytes[0] = 255 - bytes[1..].iter().sum::<u8>();
            bytes
        })
        .collect();
    let weights = store.add(&weights, count, json!({"componentType": 5121, "normalized": true, "type": "VEC4"}));
    let corners: Vec<u8> = part.corners.iter().flat_map(|c| (*c as u16).to_le_bytes()).collect();
    let corners = store.add(&corners, part.corners.len(), json!({"componentType": 5123, "type": "SCALAR"}));
    json!({
        "attributes": {"POSITION": points, "NORMAL": normals, "JOINTS_0": joints, "WEIGHTS_0": weights},
        "indices": corners,
        "material": part.material,
    })
}

fn animation(store: &mut Store, movement: &Movement) -> Value {
    let keys = movement.poses.len();
    let times: Vec<f32> = (0..keys).map(|i| movement.length * i as f32 / (keys - 1) as f32).collect();
    let times = store.floats(&times, "SCALAR", 1);
    let (mut channels, mut samplers) = (Vec::new(), Vec::new());
    let mut add = |bone: usize, path: &str, output: usize| {
        channels.push(json!({"sampler": samplers.len(), "target": {"node": bone, "path": path}}));
        samplers.push(json!({"input": times, "output": output}));
    };
    let hips = super::body::bone("hips");
    let way: Vec<f32> =
        movement.poses.iter().map(|pose| pose.bones[hips].position).flat_map(|p| [p.x, p.y, p.z]).collect();
    add(hips, "translation", store.floats(&way, "VEC3", 3));
    for bone in 1..BONES.len() {
        let turns: Vec<_> = movement.poses.iter().map(|pose| pose.bones[bone].rotation).collect();
        if turns.iter().any(|q| q.w.abs() < 1.0 - 1e-7) {
            let turns: Vec<f32> = turns.iter().flat_map(|q| [q.x, q.y, q.z, q.w]).collect();
            add(bone, "rotation", store.turns(&turns));
        }
    }
    let events: Vec<Value> = movement.events.iter().map(|(time, name)| json!({"time": time, "name": name})).collect();
    json!({"name": movement.name, "channels": channels, "samplers": samplers, "extras": {"events": events}})
}
