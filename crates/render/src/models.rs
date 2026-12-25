//! Models of `agentengine-assets` as meshes, skins and materials.
//!
//! ```no_run
//! use agentengine_assets::{Assets, Model};
//! use agentengine_render::{Scene, Texture, models};
//! # fn main() -> agentengine_core::Result<()> {
//! # let assets = Assets::open("cooked")?;
//! let model = assets.get::<Model>("fox.glb")?;
//! let images = |path: &str| models::texture(&*assets.get(path)?);
//! let materials = models::materials(&model, images)?;
//!
//! let mut scene = Scene::new();
//! // For something that stands still: one mesh, for `Mesh` and `MultiMesh`.
//! scene.add(models::mesh(&model, &materials)?);
//! // For what moves: the skin once, and a figure for each entity.
//! let figure = models::skin(&model, &materials)?.figure();
//! scene.add(figure.mesh());
//! // `let shown = poses.figure(entity, weight)` comes from `agentengine-animation`.
//! # struct Shown { matrices: Vec<agentengine_core::Transform3D>, morphs: Vec<f32> }
//! # let shown = Shown { matrices: vec![], morphs: vec![] };
//! figure.pose(&shown.matrices, &shown.morphs)?;
//! # Ok(())
//! # }
//! ```
use crate::{Bends, Declaration, Light, Lod, Material, Mesh, Pixels, Shaders, Skin, Spot, Surface, Texture, params};
use agentengine_assets::{Alpha, Finish, LightKind, Model};
use agentengine_core::{Color, Fault, Result, Transform3D, Vec3, Vec4};
use std::collections::HashMap;
use std::path::Path;

macro_rules! looks {
    ($($(#[$note:meta])* $name:ident($shader:literal)),+) => {$(
        params! {
            $(#[$note])*
            pub struct $name($shader) {
                albedo: Color = Color::WHITE,
                emission: Color = Color::BLACK,
                /// The fourth number is how much of the surface is gone, in a pattern of pixels.
                uv_x: Vec4 = Vec4::new(1., 0., 0., 0.),
                uv_y: Vec4 = Vec4::new(0., 1., 0., 0.),
                metallic: f32 = 0.,
                roughness: f32 = 1.,
                normal_scale: f32 = 1.,
                /// How much of the image of the shade counts.
                occlusion: f32 = 1.,
                /// A pixel with less alpha is not there.
                alpha_cut: f32 = 0.,
                normal_enabled: bool = false,
                occlusion_uv2: bool = false,
                double_sided: bool = false,
                unlit: bool = false,
                albedo_texture: Texture = white,
                normal_texture: Texture = white,
                /// Roughness in green and metal in blue.
                metal_texture: Texture = white,
                occlusion_texture: Texture = white,
                emission_texture: Texture = white,
            }
        }
    )+};
}
looks! {
    /// A solid surface with the images that glTF knows.
    Look("model"),
    /// The same, seen from both sides.
    DoubleLook("model_double"),
    /// With holes where the alpha is below `alpha_cut`.
    CutLook("model_cut"),
    /// Mixed with what is behind it.
    BlendLook("model_blend"),
    /// `Look` under soft light, see [`soft_material`].
    SoftLook("soft_model"),
    /// `DoubleLook` under soft light.
    SoftDoubleLook("soft_model_double"),
    /// `CutLook` under soft light.
    SoftCutLook("soft_model_cut"),
    /// `BlendLook` under soft light.
    SoftBlendLook("soft_model_blend")
}

macro_rules! from_look {
    ($name:ident, $($field:ident)+) => {
        impl From<Look> for $name {
            fn from(look: Look) -> Self {
                let Look { $($field),+ } = look;
                Self { $($field),+ }
            }
        }
    };
    ($($name:ident)+) => {$(
        from_look! {
            $name, albedo emission uv_x uv_y metallic roughness normal_scale occlusion alpha_cut normal_enabled
            occlusion_uv2 double_sided unlit albedo_texture normal_texture metal_texture occlusion_texture
            emission_texture
        }
    )+};
}
from_look! { DoubleLook CutLook BlendLook SoftLook SoftDoubleLook SoftCutLook SoftBlendLook }

/// Declare the shaders of all models, so that none has to be compiled later. Call it before
/// [`crate::Renderer::preload`].
pub fn shaders(shaders: &mut Shaders, folder: impl AsRef<Path>) -> Result<()> {
    let all = [
        Declaration::of::<Look>(),
        Declaration::of::<DoubleLook>(),
        Declaration::of::<CutLook>(),
        Declaration::of::<BlendLook>(),
    ];
    shaders.load_many(folder.as_ref(), &all)
}

/// A cooked image. Meshes that share it should share this texture, so keep it.
pub fn texture(image: &agentengine_assets::Texture) -> Result<Texture> {
    use agentengine_assets::Format as Stored;
    let format = match image.format {
        Stored::Rgba8 => crate::Format::Rgba8,
        Stored::Bc3 => crate::Format::Bc3,
        Stored::Bc5 => crate::Format::Bc5,
        Stored::Bc7 => crate::Format::Bc7,
    };
    let size = [image.width, image.height, image.layers];
    let kind = if image.layers > 1 { crate::TextureKind::Array } else { crate::TextureKind::D2 };
    // Large levels of all layers come first here, and all levels of the first layer there.
    let levels = (0..image.levels).flat_map(|level| (0..image.layers).map(move |layer| (layer, level)));
    let bytes = match format {
        crate::Format::Rgba8 => levels.flat_map(|(layer, level)| image.rgba(layer, level)).collect(),
        _ => levels.flat_map(|(layer, level)| image.level(layer, level)).copied().collect(),
    };
    Texture::mipmapped(Pixels { size, kind, format, bytes }, image.levels)
}

/// One material for each of the model. `images` gives the texture for an asset path. Change what you like in
/// the result before the meshes are made.
pub fn materials(model: &Model, mut images: impl FnMut(&str) -> Result<Texture>) -> Result<Vec<Material>> {
    let mut known: HashMap<String, Texture> = HashMap::new();
    let mut image = |path: &str| -> Result<Texture> {
        if !known.contains_key(path) {
            known.insert(path.to_owned(), images(path)?);
        }
        Ok(known[path].clone())
    };
    let one = |i| {
        let (look, alpha) = look(model, i, &mut image)?;
        Ok(match alpha {
            Alpha::Mask(_) => Material::new(CutLook::from(look)),
            Alpha::Blend => Material::new(BlendLook::from(look)),
            Alpha::Opaque if look.double_sided => Material::new(DoubleLook::from(look)),
            Alpha::Opaque => Material::new(look),
        })
    };
    (0..model.materials.len()).map(one).collect()
}

/// One material of the model for the soft light of `include/soft.wgsl`, whose sun is the fill light of the view.
pub fn soft_material(model: &Model, index: usize, mut images: impl FnMut(&str) -> Result<Texture>) -> Result<Material> {
    let (look, alpha) = look(model, index, &mut images)?;
    Ok(match alpha {
        Alpha::Mask(_) => Material::new(SoftCutLook::from(look)),
        Alpha::Blend => Material::new(SoftBlendLook::from(look)),
        Alpha::Opaque if look.double_sided => Material::new(SoftDoubleLook::from(look)),
        Alpha::Opaque => Material::new(SoftLook::from(look)),
    })
}

/// Everything about a material but its shader.
fn look(model: &Model, i: usize, images: &mut dyn FnMut(&str) -> Result<Texture>) -> Result<(Look, Alpha)> {
    let (material, none) = (&model.materials[i], Finish::default());
    let finish = model.finishes.get(i).unwrap_or(&none);
    let mut image = |path: Option<&String>| path.map_or(Ok(Texture::WHITE), |path| images(path));
    let mut look = Look {
        albedo: material.color,
        metallic: material.metallic,
        roughness: material.roughness,
        double_sided: finish.double_sided,
        unlit: finish.unlit,
        albedo_texture: image(material.image.as_ref())?,
        normal_texture: image(material.normal_map.as_ref().map(|(path, _)| path))?,
        normal_scale: material.normal_map.as_ref().map_or(1., |(_, scale)| *scale),
        normal_enabled: material.normal_map.is_some(),
        metal_texture: image(finish.metallic_roughness_image.as_ref())?,
        occlusion_texture: image(finish.occlusion_image.as_ref().map(|(path, _)| path))?,
        occlusion: finish.occlusion_image.as_ref().map_or(0., |(_, strength)| *strength),
        occlusion_uv2: finish.occlusion_uv2,
        emission_texture: image(finish.emission_image.as_ref())?,
        ..Look::default()
    };
    let shines = material.color.srgb_to_linear();
    let shines = [shines.r, shines.g, shines.b].map(|part| part * material.glow);
    let [r, g, b] = finish.emission.unwrap_or(shines);
    look.emission = Color::new(r, g, b, 1.).linear_to_srgb();
    if let Some(uv) = finish.uv {
        let (sin, cos) = agentengine_core::real::sincosf(uv.rotation);
        let [x, y] = uv.scale;
        look.uv_x = Vec4::new(cos * x, sin * y, uv.offset[0], 0.);
        look.uv_y = Vec4::new(-sin * x, cos * y, uv.offset[1], 0.);
    }
    if let Alpha::Mask(cut) = finish.alpha {
        look.alpha_cut = cut;
    }
    Ok((look, finish.alpha))
}

/// The model as it stands at rest, in one mesh. One material more than the model has is for surfaces without any.
pub fn mesh(model: &Model, materials: &[Material]) -> Result<Mesh> {
    let places = places(model);
    let joints = model.joints();
    let still: Vec<_> = joints.iter().map(|joint| places[joint.node as usize] * joint.inverse_bind).collect();
    let weights: Vec<f32> = (0..model.nodes.len())
        .filter_map(|node| model.nodes[node].mesh)
        .filter_map(|mesh| Some(model.morph(mesh)?.weights.clone()))
        .flatten()
        .collect();
    let skin = skin(model, materials)?;
    let figure = skin.figure();
    figure.pose(&still, &weights)?;
    let bent = figure.mesh();
    let surfaces = skin.mesh().surfaces().iter().zip(skin.surfaces()).enumerate();
    let surfaces = surfaces.map(|(i, (surface, bends))| {
        let positions = bent.points(i).into_owned();
        // Of each vertex the joint that it follows most.
        let bone = |k: usize| {
            let (weights, joints) = (bends.weights[k], bends.joints[k]);
            still[usize::from(joints[(0..4).fold(0, |a, b| if weights[b] > weights[a] { b } else { a })])].basis
        };
        let normals = surface.normals.iter().enumerate().map(|(k, normal)| {
            let morphs = weights.iter().zip(&bends.morphs).filter_map(|(w, list)| Some(list.get(k)?.1 * f64::from(*w)));
            let turned = bone(k).inverse().transposed() * morphs.fold(*normal, |a, b| a + b);
            turned.normalized()
        });
        let tangents = surface.tangents.iter().enumerate().map(|(k, t)| {
            let turned = (bone(k) * Vec3::new(t.x, t.y, t.z)).normalized();
            Vec4::new(turned.x, turned.y, turned.z, t.w)
        });
        Surface { positions, normals: normals.collect(), tangents: tangents.collect(), ..surface.clone() }
    });
    Mesh::new(surfaces.collect())
}

/// The model with its bones. A pose has the matrices and weights that `Rig::show` of `agentengine-animation`
/// gives. Meshes that hang on a node without a skin move with that node. The materials are as for [`mesh`].
pub fn skin(model: &Model, materials: &[Material]) -> Result<Skin> {
    let (places, joints) = (places(model), model.joints());
    let mut surfaces: Vec<Surface> = Vec::new();
    let mut bends: Vec<Bends> = Vec::new();
    // Small parts with one material become one surface.
    let mut open: HashMap<Option<u32>, usize> = HashMap::new();
    let targets: usize = (0..model.nodes.len()).map(|node| model.targets_of(node as u32)).sum();
    let mut first_target = 0;
    for (i, node) in model.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh else { continue };
        let (skin, whole) = model.joints_of(i as u32);
        // A mirrored part would show its inside.
        let first = &joints[skin.unwrap_or(whole) as usize];
        let basis = (places[first.node as usize] * first.inverse_bind).basis;
        let mirrored = basis.determinant() < 0.;
        let scale = basis.get_scale().to_array().into_iter().fold(0., |a: f32, b| a.max(b.abs()));
        let morph = model.morph(mesh);
        if node.visible {
            for (k, source) in model.meshes[mesh as usize].surfaces.iter().enumerate() {
                let (mut surface, mut own) = part(model, source, materials, (skin, whole, scale))?;
                if mirrored {
                    mirror(&mut surface);
                }
                let joined = morph.is_none();
                if let Some(known) = open.get(&source.material).filter(|_| joined) {
                    join(&mut surfaces[*known], surface);
                    bends[*known].joints.extend(own.joints);
                    bends[*known].weights.extend(own.weights);
                    continue;
                }
                if joined {
                    open.insert(source.material, surfaces.len());
                }
                if let Some(morph) = morph {
                    own.morphs = vec![Vec::new(); targets];
                    for target in 0..morph.names.len().max(morph.weights.len()) {
                        own.morphs[first_target + target] = model.morph_offsets(morph, k, target);
                    }
                }
                surfaces.push(surface);
                bends.push(own);
            }
        }
        first_target += model.targets_of(i as u32);
    }
    if surfaces.is_empty() {
        return Err(Fault::new("The model shows no mesh").fix("Export at least one visible mesh with it"));
    }
    Skin::new(Mesh::new(surfaces)?, bends, joints.len())
}

fn part(
    model: &Model,
    source: &agentengine_assets::Surface,
    materials: &[Material],
    (skin, whole, scale): (Option<u32>, u32, f32),
) -> Result<(Surface, Bends)> {
    let count = source.vertices as usize;
    let wide = |joint: u32| u16::try_from(joint).map_err(|_| Fault::new("A model can have at most 65536 joints"));
    let whole = ([wide(whole)?, 0, 0, 0], [1., 0., 0., 0.]);
    let mut bends = Bends { joints: vec![whole.0; count], weights: vec![whole.1; count], ..Bends::default() };
    if let Some(skin) = skin {
        for (i, (joints, weights)) in model.influences(source).into_iter().enumerate() {
            if weights.iter().any(|weight| *weight > 0.) {
                for (own, joint) in bends.joints[i].iter_mut().zip(joints) {
                    *own = wide(skin + u32::from(joint))?;
                }
                bends.weights[i] = weights;
            }
        }
    }
    let bumpy = source.material.is_some_and(|m| model.materials[m as usize].normal_map.is_some());
    let mut lods: Vec<Lod> = Vec::new();
    for lod in source.lods.iter().filter(|lod| lod.indices > 0) {
        // No point of it is further off than one pixel.
        let pixels = 1. / (lod.edge * scale).max(1e-6);
        if lods.last().is_none_or(|last| pixels < last.pixels) {
            lods.push(Lod { pixels, indices: model.corners(lod.first_index, lod.indices) });
        }
    }
    let surface = Surface {
        positions: model.points(source),
        normals: model.directions(source),
        tangents: if bumpy { model.tangents_of(source).into_iter().map(Vec4::from).collect() } else { Vec::new() },
        colors: model.colors(source).iter().map(|c| Color::from(c.map(|v| f32::from(v) / 255.))).collect(),
        uv: model.uvs(source),
        uv2: model.uvs2(source),
        indices: model.corners(source.first_index, source.indices),
        lods,
        material: Some(match source.material {
            Some(i) => materials.get(i as usize).cloned().ok_or_else(|| {
                Fault::new(format!("{} materials for a model with {}", materials.len(), model.materials.len()))
                    .fix("Pass what `models::materials` gave")
            })?,
            None => materials.get(model.materials.len()).cloned().unwrap_or_else(|| Material::new(Look::default())),
        }),
        ..Surface::default()
    };
    Ok((surface, bends))
}

/// Turn all triangles around.
fn mirror(surface: &mut Surface) {
    let lists = surface.lods.iter_mut().map(|lod| &mut lod.indices).chain([&mut surface.indices]);
    for face in lists.flat_map(|list| list.as_chunks_mut::<3>().0) {
        face.swap(1, 2);
    }
    surface.tangents.iter_mut().for_each(|tangent| tangent.w = -tangent.w);
}

fn join(into: &mut Surface, more: Surface) {
    let first = into.positions.len() as u32;
    // Each level holds the level of both that is as coarse. One without so many stays as it is.
    let mut lods: Vec<Lod> = Vec::new();
    for i in 0..into.lods.len().max(more.lods.len()) {
        let of = |surface: &Surface| match surface.lods.get(i).or(surface.lods.last()) {
            Some(lod) => (lod.pixels, lod.indices.clone()),
            None => (f32::INFINITY, surface.indices.clone()),
        };
        let ((a, mut indices), (b, others)) = (of(into), of(&more));
        indices.extend(others.iter().map(|i| first + i));
        let pixels = a.min(b);
        if lods.last().is_some_and(|last| last.pixels <= pixels) {
            lods.pop();
        }
        lods.push(Lod { pixels, indices });
    }
    into.lods = lods;
    into.positions.extend(more.positions);
    into.normals.extend(more.normals);
    into.tangents.extend(more.tangents);
    into.colors.extend(more.colors);
    into.uv.extend(more.uv);
    into.uv2.extend(more.uv2);
    into.indices.extend(more.indices.iter().map(|i| first + i));
}

/// Where the nodes are at rest, in the space of the model.
fn places(model: &Model) -> Vec<Transform3D> {
    let mut places: Vec<Transform3D> = Vec::with_capacity(model.nodes.len());
    for node in &model.nodes {
        let above = node.parent.map_or(Transform3D::IDENTITY, |parent| places[parent as usize]);
        places.push(above * node.transform);
    }
    places
}

/// The lamps of a model with their places in it. The number is that of the node, for lamps on moving parts. A
/// sun belongs to the [`crate::Environment`] and is left out.
pub fn lights(model: &Model) -> Vec<(usize, Transform3D, Light)> {
    let places = places(model);
    let lamp = |light: &agentengine_assets::Light| {
        let spot = match light.kind {
            LightKind::Directional => return None,
            LightKind::Point => None,
            LightKind::Spot(_, outer) => Some(Spot { shadow: false, angle: outer.to_degrees(), attenuation: 1. }),
        };
        // Without a range it goes as far as it is brighter than a hundredth.
        let range = light.range.unwrap_or_else(|| (light.intensity * 100.).sqrt()).clamp(0.1, 1000.);
        let [r, g, b] = light.color;
        let color = Color::new(r, g, b, 1.).linear_to_srgb();
        let light_ =
            Light { color, energy: light.intensity, range: range.into(), attenuation: 2., spot, ..Light::default() };
        Some((light.node as usize, places[light.node as usize], light_))
    };
    model.lights.iter().filter_map(lamp).collect()
}

#[cfg(doctest)]
#[doc = include_str!("../Figures.md")]
struct Figures;
