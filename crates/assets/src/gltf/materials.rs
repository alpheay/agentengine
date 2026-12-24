//! Materials, images and lights of a glTF file.
use super::reader::{self, Reader};
use super::source::{self, TextureTransform, TextureUse};
use crate::figure::{Alpha, Finish, Light, LightKind, UvTransform};
use crate::model::Material;
use agentengine_core::{Color, Fault, Result};
use std::collections::BTreeMap;

/// Finds the asset paths of images, and collects those that are inside the file.
pub(super) struct Images<'a> {
    reader: &'a Reader<'a>,
    /// Asset path of the model.
    model: &'a str,
    /// The path of each image that is in use.
    paths: BTreeMap<usize, String>,
    inside: Vec<(String, Vec<u8>)>,
}

impl<'a> Images<'a> {
    pub fn new(reader: &'a Reader<'a>, model: &'a str) -> Self {
        Self { reader, model, paths: BTreeMap::new(), inside: Vec::new() }
    }

    /// The asset path of the image of a texture. None, with a note, if it is of an unknown kind.
    fn path(&mut self, texture: &TextureUse) -> Result<Option<String>> {
        let missing = || Fault::new(format!("texture {} is missing", texture.index)).fix("export the model again");
        let document = self.reader.document;
        let entry = document.textures.get(texture.index).ok_or_else(missing)?;
        let Some(index) = entry.extensions.webp.as_ref().map(|webp| webp.source).or(entry.source) else {
            self.reader.note(format!("texture {} is of a kind that is not read, and is left out", texture.index));
            return Ok(None);
        };
        if let Some(path) = self.paths.get(&index) {
            return Ok(Some(path.clone()));
        }
        let image = document.images.get(index).ok_or_else(missing)?;
        let bytes = match (&image.uri, image.buffer_view) {
            (Some(uri), _) => match reader::embedded(uri) {
                Some(bytes) => bytes?,
                None => {
                    let path = reader::beside(super::folder(self.model), uri);
                    self.paths.insert(index, path.clone());
                    return Ok(Some(path));
                }
            },
            (None, Some(view)) => self.reader.view(view).ok_or_else(missing)?.to_vec(),
            (None, None) => return Err(missing()),
        };
        let name =
            if image.name.is_empty() { format!("image{index}") } else { image.name.replace(['/', '\\', '#'], "_") };
        let mut path = format!("{}#{name}", self.model);
        if self.inside.iter().any(|(known, _)| *known == path) {
            path = format!("{path}.{index}");
        }
        self.inside.push((path.clone(), bytes));
        self.paths.insert(index, path.clone());
        Ok(Some(path))
    }

    pub fn finish(self) -> Vec<(String, Vec<u8>)> {
        self.inside
    }
}

/// The materials, and their finishes if any of them needs one.
pub(super) fn read(reader: &Reader, images: &mut Images) -> Result<(Vec<Material>, Vec<Finish>)> {
    let mut all = (Vec::new(), Vec::new());
    for source in &reader.document.materials {
        let (material, finish) = one(reader, source, images)
            .map_err(|fault| Fault { cause: format!("material {}: {}", source.name, fault.cause), ..fault })?;
        all.0.push(material);
        all.1.push(finish);
    }
    if all.1.iter().all(|finish| *finish == Finish::default()) {
        all.1.clear();
    }
    Ok(all)
}

fn one(reader: &Reader, m: &source::Material, images: &mut Images) -> Result<(Material, Finish)> {
    let pbr = &m.pbr_metallic_roughness;
    let mut find = |texture: &Option<TextureUse>| match texture {
        Some(texture) => images.path(texture),
        None => Ok(None),
    };
    let mut material = Material {
        name: m.name.clone(),
        shader: m.extras.shader.clone(),
        color: m.extras.color.or(pbr.base_color_factor.map(reader::srgb)).unwrap_or(Color::ONE),
        metallic: pbr.metallic_factor.unwrap_or(1.0),
        roughness: pbr.roughness_factor.unwrap_or(1.0),
        glow: m.extras.glow.unwrap_or(0.0),
        lens: m.extras.lens,
        image: find(&pbr.base_color_texture)?,
        normal_map: find(&m.normal_texture)?
            .map(|path| (path, m.normal_texture.as_ref().and_then(|t| t.scale).unwrap_or(1.0))),
    };
    if let Some(old) = &m.extensions.glossiness {
        reader.note(format!("material {} is of the old specular kind and shown without its reflections", m.name));
        material.color = m.extras.color.or(old.diffuse_factor.map(reader::srgb)).unwrap_or(Color::ONE);
        material.image = find(&old.diffuse_texture)?;
        material.metallic = 0.0;
        material.roughness = 1.0 - old.glossiness_factor.unwrap_or(1.0);
    }

    let emission_image = find(&m.emissive_texture)?;
    let strength = m.extensions.emissive.as_ref().and_then(|e| e.emissive_strength).unwrap_or(1.0);
    let emission = m.emissive_factor.unwrap_or([0.0; 3]).map(|c| c * strength);
    let shines = emission.iter().any(|c| *c > 0.0);
    let occlusion = m.occlusion_texture.as_ref().filter(|t| t.strength != Some(0.0));
    let uses = [&pbr.base_color_texture, &pbr.metallic_roughness_texture, &m.normal_texture, &m.emissive_texture];
    let uses: Vec<&TextureUse> = uses.into_iter().flatten().chain(occlusion).collect();
    let set = |t: &TextureUse| t.extensions.transform.and_then(|t| t.tex_coord).unwrap_or(t.tex_coord);
    if uses.iter().any(|t| set(t) > 0 && !occlusion.is_some_and(|o| std::ptr::eq(*t, o) && set(t) == 1)) {
        reader
            .note(format!("material {} uses other texture coordinates than the first, which it gets instead", m.name));
    }
    let transforms: Vec<Option<UvTransform>> =
        uses.iter().filter(|t| set(t) == 0).map(|t| t.extensions.transform.and_then(moved)).collect();
    if transforms.windows(2).any(|w| w[0] != w[1]) {
        reader.note(format!("the images of material {} are moved differently, all follow the first", m.name));
    }
    let alpha = match m.alpha_mode.as_deref() {
        Some("MASK") => Alpha::Mask(m.alpha_cutoff.unwrap_or(0.5)),
        Some("BLEND") => Alpha::Blend,
        _ => Alpha::Opaque,
    };
    let finish = Finish {
        emission: shines.then_some(emission),
        emission_image: emission_image.filter(|_| shines),
        metallic_roughness_image: find(&pbr.metallic_roughness_texture)?,
        occlusion_image: match occlusion {
            Some(texture) => images.path(texture)?.map(|path| (path, texture.strength.unwrap_or(1.0))),
            None => None,
        },
        occlusion_uv2: occlusion.is_some_and(|t| set(t) == 1),
        alpha,
        double_sided: m.double_sided,
        unlit: m.extensions.unlit.is_some(),
        uv: transforms.first().copied().flatten(),
    };
    Ok((material, finish))
}

fn moved(from: TextureTransform) -> Option<UvTransform> {
    let to = UvTransform {
        offset: from.offset.unwrap_or([0.0; 2]),
        rotation: from.rotation.unwrap_or(0.0),
        scale: from.scale.unwrap_or([1.0; 2]),
    };
    (to != UvTransform { offset: [0.0; 2], rotation: 0.0, scale: [1.0; 2] }).then_some(to)
}

pub(super) fn lights(reader: &Reader, places: &[Option<u32>]) -> Vec<Light> {
    let list = &reader.document.extensions.lights.lights;
    let read = |(node, place): (&source::Node, &Option<u32>)| {
        let light = list.get(node.extensions.light.as_ref()?.light)?;
        let kind = match &*light.kind {
            "directional" => LightKind::Directional,
            "point" => LightKind::Point,
            "spot" => LightKind::Spot(
                light.spot.inner_cone_angle.unwrap_or(0.0),
                light.spot.outer_cone_angle.unwrap_or(std::f32::consts::FRAC_PI_4),
            ),
            other => {
                reader.note(format!("the light {} is of the unknown kind {other}", light.name));
                return None;
            }
        };
        Some(Light {
            node: (*place)?,
            name: light.name.clone(),
            kind,
            color: light.color.unwrap_or([1.0; 3]),
            intensity: light.intensity.unwrap_or(1.0),
            range: light.range,
        })
    };
    reader.document.nodes.iter().zip(places).filter_map(read).collect()
}
