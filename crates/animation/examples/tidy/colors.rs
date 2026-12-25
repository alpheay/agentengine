//! The colours of a model: which there are, and faces that get a material of their own by them.
use crate::body::{Shape, Surface};
use crate::options::Options;
use agentengine_animation::Names;
use agentengine_assets::{Finish, Material};
use agentengine_core::{Color, Fault, Result, Vec3};
use agentengine_reflect::parse;
use image::RgbaImage;
use std::collections::BTreeMap;

/// Lightness, then green to red and blue to yellow, as an eye sees them.
type Seen = [f64; 3];

fn seen(color: Color) -> Seen {
    let c = color.srgb_to_linear();
    let [r, g, b] = [c.r, c.g, c.b].map(f64::from);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_994_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

/// Shades of one colour are near each other.
fn apart(a: Seen, b: Seen) -> f64 {
    let d = [0.35 * (a[0] - b[0]), a[1] - b[1], a[2] - b[2]];
    d.iter().map(|d| d * d).sum::<f64>().sqrt()
}

/// The colour of a face: that of its material and its corners, and of the picture at its middle.
fn face(surface: &Surface, corners: [u32; 3], material: &Material, picture: Option<&RgbaImage>) -> Color {
    let vertices = corners.map(|corner| surface.vertices[corner as usize]);
    let mean = |pick: &dyn Fn(usize) -> f32| (pick(0) + pick(1) + pick(2)) / 3.0;
    let vertex = |k: usize| mean(&|i| f32::from(vertices[i].color[k]) / 255.0);
    let own = material.color;
    let mut color = Color { r: own.r * vertex(0), g: own.g * vertex(1), b: own.b * vertex(2), a: 1.0 };
    if let Some(picture) = picture {
        let at = |k: usize, size: u32| {
            let n = mean(&|i| vertices[i].uv[k]).rem_euclid(1.0);
            ((n * size as f32) as u32).min(size - 1)
        };
        let texel = picture.get_pixel(at(0, picture.width()), at(1, picture.height())).0;
        let [r, g, b, _] = texel.map(|n| f32::from(n) / 255.0);
        color = Color { r: color.r * r, g: color.g * g, b: color.b * b, a: 1.0 };
    }
    color
}

fn area(surface: &Surface, corners: [u32; 3]) -> f64 {
    let [a, b, c]: [Vec3; 3] = corners.map(|corner| surface.vertices[corner as usize].point);
    (b - a).cross(c - a).length() / 2.0
}

/// A colour that was found, how much of the surface has it, and the bones where most of that is.
pub struct Found {
    pub color: Color,
    pub share: f64,
    pub bones: Vec<usize>,
}

/// The colours of the shapes, the largest first.
pub fn find(shapes: &[Shape], materials: &[(Material, Finish)], pictures: &BTreeMap<String, RgbaImage>) -> Vec<Found> {
    struct Heap {
        color: [f64; 3],
        area: f64,
        bones: BTreeMap<usize, f64>,
    }
    let mut heaps: Vec<Heap> = Vec::new();
    for shape in shapes {
        for surface in &shape.surfaces {
            let Some((material, _)) = surface.material.map(|m| &materials[m]) else { continue };
            let picture = material.image.as_ref().and_then(|path| pictures.get(path));
            for corners in surface.corners.as_chunks::<3>().0 {
                let color = face(surface, *corners, material, picture);
                let (size, own) = (area(surface, *corners), seen(color));
                let mean = |heap: &Heap| {
                    let [r, g, b] = heap.color.map(|n| (n / heap.area.max(1e-12)) as f32);
                    seen(Color { r, g, b, a: 1.0 })
                };
                let near = heaps.iter().position(|heap| apart(mean(heap), own) < 0.05);
                let heap = near.unwrap_or_else(|| {
                    heaps.push(Heap { color: [0.0; 3], area: 0.0, bones: BTreeMap::new() });
                    heaps.len() - 1
                });
                let heap = &mut heaps[heap];
                let size = size.max(1e-12);
                heap.area += size;
                [color.r, color.g, color.b]
                    .iter()
                    .zip(&mut heap.color)
                    .for_each(|(n, sum)| *sum += f64::from(*n) * size);
                let joint = surface.vertices[corners[0] as usize].joints[0].0;
                if let Some(bone) = shape.joints.get(joint).map(|(bone, _)| *bone).or(shape.bone) {
                    *heap.bones.entry(bone).or_default() += size;
                }
            }
        }
    }
    let whole: f64 = heaps.iter().map(|heap| heap.area).sum();
    let mut found: Vec<Found> = heaps
        .into_iter()
        .map(|heap| {
            let [r, g, b] = heap.color.map(|n| (n / heap.area) as f32);
            let mut bones: Vec<(usize, f64)> = heap.bones.into_iter().collect();
            bones.sort_by(|a, b| b.1.total_cmp(&a.1));
            let bones = bones.into_iter().take(3).map(|(bone, _)| bone).collect();
            Found { color: Color { r, g, b, a: 1.0 }, share: heap.area / whole, bones }
        })
        .collect();
    found.sort_by(|a, b| b.share.total_cmp(&a.share));
    found
}

/// Take the faces out of the shapes whose colour is, of all that were found, the one next to a wanted one.
pub fn take(
    shapes: &mut [Shape],
    materials: &[(Material, Finish)],
    pictures: &BTreeMap<String, RgbaImage>,
    found: &[Found],
    wanted: &Names,
) -> Result<Vec<Surface>> {
    if shapes.iter().any(|shape| shape.bone.is_some() || !shape.joints.is_empty()) {
        return Err(Fault::new("only a thing without bones can be taken apart by its colours"));
    }
    let nearest = |color: Color| {
        let to = |heap: &Found| apart(seen(heap.color), seen(color));
        (0..found.len()).min_by(|a, b| to(&found[*a]).total_cmp(&to(&found[*b])))
    };
    let wanted: Vec<_> =
        wanted.0.iter().map(|color| parse(&color.as_str().into()).map(nearest)).collect::<Result<_>>()?;
    let mut taken = Vec::new();
    for surface in shapes.iter_mut().flat_map(|shape| &mut shape.surfaces) {
        let Some((material, _)) = surface.material.map(|m| &materials[m]) else { continue };
        let picture = material.image.as_ref().and_then(|path| pictures.get(path));
        let is_wanted = |corners: &[u32; 3]| wanted.contains(&nearest(face(surface, *corners, material, picture)));
        let (out, left): (Vec<[u32; 3]>, Vec<[u32; 3]>) =
            surface.corners.as_chunks::<3>().0.iter().partition(|corners| is_wanted(corners));
        if !out.is_empty() {
            let mut new = Surface {
                material: surface.material,
                vertices: surface.vertices.clone(),
                corners: out.into_flattened(),
            };
            new.weld();
            taken.push(new);
            surface.corners = left.into_flattened();
            surface.weld();
        }
    }
    shapes.iter_mut().for_each(|shape| shape.surfaces.retain(|surface| !surface.corners.is_empty()));
    Ok(taken)
}

/// Give every face the material that is named after the nearest of the given colours. The new ones differ from the
/// old ones in nothing but the name.
pub fn split(
    shapes: &mut [Shape],
    materials: &mut Vec<(Material, Finish)>,
    pictures: &BTreeMap<String, RgbaImage>,
    options: &Options,
) {
    if options.colors.is_empty() {
        return;
    }
    let colors: Vec<(&String, Seen)> = options.colors.iter().map(|(name, color)| (name, seen(*color))).collect();
    let mut known: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for shape in shapes {
        let mut parts: BTreeMap<Option<usize>, Surface> = BTreeMap::new();
        for surface in std::mem::take(&mut shape.surfaces) {
            for corners in surface.corners.as_chunks::<3>().0 {
                let new = surface.material.map(|old| {
                    let picture = materials[old].0.image.as_ref().and_then(|path| pictures.get(path));
                    let own = seen(face(&surface, *corners, &materials[old].0, picture));
                    let near =
                        (0..colors.len()).min_by(|a, b| apart(colors[*a].1, own).total_cmp(&apart(colors[*b].1, own)));
                    let near = near.unwrap_or(0);
                    *known.entry((old, near)).or_insert_with(|| {
                        let (mut material, finish) = materials[old].clone();
                        material.name.clone_from(colors[near].0);
                        materials.push((material, finish));
                        materials.len() - 1
                    })
                });
                let part =
                    parts.entry(new).or_insert_with(|| Surface { material: new, vertices: vec![], corners: vec![] });
                for corner in corners {
                    part.corners.push(part.vertices.len() as u32);
                    part.vertices.push(surface.vertices[*corner as usize]);
                }
            }
        }
        shape.surfaces = parts.into_values().collect();
        shape.surfaces.iter_mut().for_each(Surface::weld);
    }
}
