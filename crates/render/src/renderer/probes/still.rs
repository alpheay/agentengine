//! What of a scene stands still, and a name for that which is the same in every run of a program.
use super::{Probes, Result};
use crate::{Content, Light, Material, Mesh, Node, NodeId, Pose, Scene, Texture, Uniform};
use std::collections::HashMap;

/// Anything in this code that changes the light for the same scene gets the next number. The shaders count by their text.
const VERSION: u64 = 1;

/// Whether a node throws light back and stops it.
pub fn counts(node: &Node) -> bool {
    let is_mesh = match &node.content {
        Content::Mesh(mesh) => mesh.bent().is_none(),
        Content::MultiMesh(all) => all.mesh.bent().is_none() && !all.active().is_empty(),
        _ => false,
    };
    // One that begins further away is the simpler version of another one.
    is_mesh && node.range.is_none_or(|range| range.begin <= 0.)
}

/// Two times 64 bits. It is not made to stand up against somebody who looks for two scenes with the same name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name([u64; 2]);
impl Name {
    pub fn new(kind: u64) -> Self {
        Self([kind ^ 0x9e37_79b9_7f4a_7c15, kind.rotate_left(32) ^ 0xc2b2_ae3d_27d4_eb4f])
    }
    pub fn add(&mut self, word: u64) {
        let [a, b] = self.0;
        let mix = |v: u64, by: u64| {
            let wide = u128::from(v) * u128::from(by);
            (wide >> 64) as u64 ^ wide as u64
        };
        self.0 = [
            mix(a ^ word, 0xa076_1d64_78bd_642f).wrapping_add(b),
            mix(b ^ word.rotate_left(29), 0xe703_7ed1_a0b4_28db).wrapping_add(a.rotate_left(17)),
        ];
    }
    fn bytes(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        words.iter().for_each(|word| self.add(u64::from_le_bytes(*word)));
        rest.iter().for_each(|byte| self.add(u64::from(*byte)));
        self.add(bytes.len() as u64);
    }
    fn floats(&mut self, numbers: impl IntoIterator<Item = f32>) {
        // 0 and -0 are the same place.
        numbers.into_iter().for_each(|v| self.add(u64::from((v + 0.).to_bits())));
    }
    fn name(&mut self, other: Self) {
        other.0.iter().for_each(|word| self.add(*word));
    }
    /// For parts that have no order.
    fn sum(&mut self, other: Self) {
        self.0 = std::array::from_fn(|i| self.0[i].wrapping_add(other.0[i]));
    }
}
pub fn hash(bytes: &[u8]) -> u64 {
    let mut name = Name::new(8);
    name.bytes(bytes);
    name.0[0]
}
impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:016x}{:016x}", self.0[0], self.0[1])
    }
}

/// The names of what does not change while it exists.
#[derive(Default)]
pub struct Names {
    meshes: HashMap<usize, (Mesh, Name)>,
    materials: HashMap<(usize, u64), (Material, Name)>,
    textures: HashMap<usize, (Texture, Name)>,
    /// Those of the nodes. They give the order in which things are drawn, where two surfaces lie in the same place.
    pub nodes: HashMap<NodeId, Name>,
}

/// What stands still, as far as a picture has to know it.
pub struct Still {
    /// Changes with every edit of a node that counts.
    pub stamp: Name,
    /// Each with the way up to which nothing casts a shadow, see `LampShadow::near`.
    pub lamps: Vec<(Pose, Light, f64)>,
    pub nodes: usize,
}
impl Still {
    pub fn new(scene: &Scene, wanted: &Probes) -> Self {
        let mut stamp = boxes(wanted);
        // Another scene counts its edits from the start again.
        stamp.add(scene.stamp().0);
        let (mut lamps, mut nodes) = (Vec::new(), 0);
        scene.visit(wanted.layers, |id, node, pose| {
            if let Content::Light(light) = &node.content {
                lamps.push((pose, *light, node.casts.map_or(0., |shadow| shadow.near)));
            }
            if !counts(node) {
                return;
            }
            nodes += 1;
            stamp.add(scene.revision(id).unwrap_or_default());
            pose.axes.as_flattened().iter().chain(&pose.origin).for_each(|v| stamp.add(v.to_bits()));
            for material in materials(node) {
                stamp.add(material.key() as u64);
                stamp.add(material.revision());
            }
        });
        Self { stamp, lamps, nodes }
    }
}
fn materials(node: &Node) -> impl Iterator<Item = &Material> {
    let mesh = match &node.content {
        Content::Mesh(mesh) => Some(mesh),
        Content::MultiMesh(all) => Some(&all.mesh),
        _ => None,
    };
    mesh.into_iter().flat_map(move |mesh| (0..mesh.surfaces().len()).filter_map(|i| node.surface_material(mesh, i)))
}
pub fn boxes(wanted: &Probes) -> Name {
    let mut name = Name::new(VERSION);
    for grid in &wanted.grids {
        name.floats(grid.center.to_array().into_iter().chain(grid.size.to_array()).chain([grid.spacing]));
    }
    name
}

impl Names {
    /// The name of all that stands still. It does not depend on the order of the nodes, nor on how copies are put
    /// together. `text` is that of the baker, and `shader` gives that of a surface.
    pub fn of(
        &mut self,
        scene: &Scene,
        wanted: &Probes,
        text: u64,
        mut shader: impl FnMut(&str) -> Result<u64>,
    ) -> Result<Name> {
        let old = std::mem::take(self);
        let mut sum = boxes(wanted);
        sum.add(text);
        let mut fault = None;
        scene.visit(wanted.layers, |id, node, pose| {
            if !counts(node) || fault.is_some() {
                return;
            }
            let (mesh, copies) = match &node.content {
                Content::Mesh(mesh) => (mesh, None),
                Content::MultiMesh(all) => (&all.mesh, Some(all.active())),
                _ => return,
            };
            let mut look = Name::new(2);
            look.name(self.mesh(mesh, &old));
            look.add(u64::from(node.shadow == crate::Shadow::Off) | u64::from(node.plain_normals()) << 1);
            for i in 0..mesh.surfaces().len() {
                let Some(material) = node.surface_material(mesh, i) else {
                    look.add(0);
                    continue;
                };
                match shader(material.shader()) {
                    Ok(text) => look.add(text),
                    Err(one) => fault = Some(one),
                }
                look.name(self.material(material, &old));
            }
            let mut all = Name([0; 2]);
            let mut one = |place: Pose, color: [f32; 4], custom: [f32; 4]| {
                let mut name = look;
                name.floats(place.axes.as_flattened().iter().chain(&place.origin).map(|v| *v as f32));
                name.floats(color.into_iter().chain(custom));
                all.sum(name);
            };
            match copies {
                None => one(pose, [1.; 4], [0.; 4]),
                Some(copies) => {
                    for copy in copies {
                        one(pose.mul(&Pose::from(copy.transform)), copy.color.to_array(), copy.custom);
                    }
                }
            }
            sum.sum(all);
            self.nodes.insert(id, all);
        });
        fault.map_or(Ok(sum), Err)
    }

    fn mesh(&mut self, mesh: &Mesh, old: &Self) -> Name {
        let key = mesh.key();
        if let Some((_, name)) = self.meshes.get(&key).or_else(|| old.meshes.get(&key)) {
            let name = *name;
            self.meshes.entry(key).or_insert_with(|| (mesh.clone(), name));
            return name;
        }
        let mut name = Name::new(3);
        for surface in mesh.surfaces() {
            name.add(surface.primitive as u64);
            name.bytes(bytemuck::cast_slice(&surface.indices));
            let mut part = |numbers: &mut dyn Iterator<Item = f32>| {
                name.add(7);
                name.floats(numbers);
            };
            part(&mut surface.positions.iter().flat_map(|v| v.to_array()));
            part(&mut surface.normals.iter().flat_map(|v| v.to_array()));
            part(&mut surface.tangents.iter().flat_map(|v| v.to_array()));
            part(&mut surface.colors.iter().flat_map(|v| v.to_array()));
            part(&mut surface.uv.iter().chain(&surface.uv2).flat_map(|v| v.to_array()));
            for level in &surface.lods {
                name.floats([level.pixels]);
                name.bytes(bytemuck::cast_slice(&level.indices));
            }
        }
        self.meshes.insert(key, (mesh.clone(), name));
        name
    }
    fn material(&mut self, material: &Material, old: &Self) -> Name {
        let key = (material.key(), material.revision());
        if let Some((_, name)) = self.materials.get(&key).or_else(|| old.materials.get(&key)) {
            let name = *name;
            // The pictures of it are known longer than the material that has them.
            self.materials.entry(key).or_insert_with(|| (material.clone(), name));
            return name;
        }
        let mut name = Name::new(4);
        for (field, value) in material.fields() {
            name.bytes(field.as_bytes());
            self.uniform(&mut name, &value, old);
        }
        self.materials.insert(key, (material.clone(), name));
        name
    }
    fn uniform(&mut self, name: &mut Name, value: &Uniform, old: &Self) {
        match value {
            Uniform::Numbers(all, _) => all.iter().for_each(|v| name.add(v.to_bits())),
            Uniform::Float(v) => name.floats([*v]),
            Uniform::Signed(v) => name.add(*v as u64),
            Uniform::Unsigned(v) => name.add(u64::from(*v)),
            Uniform::Vec2(v) => name.floats(*v),
            Uniform::Vec3(v) => name.floats(*v),
            Uniform::Vec4(v) => name.floats(*v),
            Uniform::Mat3(v) => name.floats(v.as_flattened().iter().copied()),
            Uniform::Mat4(v) => name.floats(v.as_flattened().iter().copied()),
            Uniform::Texture(texture) => name.name(self.texture(texture, old)),
            Uniform::Array(all) => all.iter().for_each(|one| self.uniform(name, one, old)),
        }
    }
    fn texture(&mut self, texture: &Texture, old: &Self) -> Name {
        let mut name = Name::new(5);
        let (pixels, levels) = match texture {
            Texture::White => return Name::new(6),
            Texture::Black => return Name::new(7),
            // Nobody knows what somebody will draw on it.
            Texture::Target(size) => {
                size.iter().for_each(|n| name.add(u64::from(*n)));
                return name;
            }
            Texture::Image(pixels) => (pixels, 1),
            Texture::Mipmapped(pixels, levels) => (pixels, *levels),
        };
        let key = std::sync::Arc::as_ptr(pixels) as usize;
        if let Some((_, name)) = self.textures.get(&key).or_else(|| old.textures.get(&key)) {
            let name = *name;
            self.textures.entry(key).or_insert_with(|| (texture.clone(), name));
            return name;
        }
        pixels.size.iter().chain([&levels]).for_each(|n| name.add(u64::from(*n)));
        name.add(pixels.kind as u64);
        name.add(pixels.format as u64);
        name.bytes(&pixels.bytes);
        self.textures.insert(key, (texture.clone(), name));
        name
    }
}
