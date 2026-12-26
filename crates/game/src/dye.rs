//! Other colors for a model: by its materials, and by the colors that its pictures have.
use crate::library::Library;
use crate::look::Look;
use agentengine_assets::{Material, Model, Texture as Stored};
use agentengine_core::{Color, Fault, Vec2, Vec3};
use agentengine_reflect::{Reflect, closest};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Lightness, then green to red and blue to yellow, as an eye sees them (Oklab).
pub(crate) type Seen = [f64; 3];

pub(crate) fn seen(color: Color) -> Seen {
    let c = color.srgb_to_linear();
    of_light([c.r, c.g, c.b].map(f64::from))
}
/// The same for linear light.
pub(crate) fn of_light([r, g, b]: [f64; 3]) -> Seen {
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_994_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}
pub(crate) fn shown([lightness, a, b]: Seen) -> Color {
    let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    let part = |v: f64| v.clamp(0., 1.) as f32;
    Color {
        r: part(4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s),
        g: part(-1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s),
        b: part(-0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s),
        a: 1.,
    }
    .linear_to_srgb()
}
/// Shades of one color are near each other.
fn apart(a: Seen, b: Seen) -> f64 {
    let d = [0.35 * (a[0] - b[0]), a[1] - b[1], a[2] - b[2]];
    d.iter().map(|d| d * d).sum::<f64>().sqrt()
}
/// Colors that are nearer than this are one.
const SAME: f64 = 0.05;

/// Whether one color is the other in more or less light, such as the two ends of a gradient. Greys never are: steel,
/// hair and teeth differ in nothing else.
fn is_shade(a: Seen, b: Seen) -> bool {
    let strength = |c: Seen| c[1].hypot(c[2]) / c[0].max(0.02);
    let (x, y) = (strength(a), strength(b));
    let between = (a[1] * b[1] + a[2] * b[2]) / (a[1].hypot(a[2]) * b[1].hypot(b[2])).max(1e-9);
    // 12 degrees of hue.
    x.min(y) > 0.1 && x.max(y) < 1.3 * x.min(y) && between > 0.978
}

/// A color of a picture, and how it changes: like the first of the two, which becomes the second.
#[derive(Clone, Copy)]
pub struct Dye {
    of: Color,
    change: Option<(Color, Color)>,
}

fn code(color: Color) -> String {
    format!("#{}", color.to_html(false))
}

/// A color of the pictures of a model.
pub struct Found {
    pub color: Color,
    /// Of all of its surface.
    pub share: f64,
    /// Where most of it is.
    pub bone: String,
}

/// Each triangle with the color that is seen in its middle. `other` is a picture in place of its own.
fn faces(file: &Model, other: Option<&str>, library: &Library, visit: &mut dyn FnMut(usize, Color, f64, u32)) {
    struct Picture {
        width: u32,
        height: u32,
        texels: Vec<u8>,
    }
    let open = |stored: Arc<Stored>| Picture { width: stored.width, height: stored.height, texels: stored.rgba(0, 0) };
    let mut pictures: BTreeMap<String, Option<Picture>> = BTreeMap::new();
    let image = |material: &'_ Material| material.image.as_deref().map(|own| other.unwrap_or(own).to_owned());
    for material in &file.materials {
        if let Some(path) = image(material) {
            // A missing one is told where it is drawn.
            pictures.entry(path).or_insert_with_key(|path| {
                let found = library.find::<Stored>(path).ok().map(|(_, stored)| stored);
                found.filter(|stored| stored.layers == 1).map(open)
            });
        }
    }
    for (i, node) in file.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh.and_then(|mesh| file.meshes.get(mesh as usize)) else { continue };
        let (skin, whole) = file.joints_of(i as u32);
        for surface in &mesh.surfaces {
            let Some(index) = surface.material.map(|index| index as usize) else { continue };
            let Some(material) = file.materials.get(index) else { continue };
            let picture = image(material).and_then(|path| pictures.get(&path)?.as_ref());
            let (points, uvs, colors) = (file.points(surface), file.uvs(surface), file.colors(surface));
            let bends = file.influences(surface);
            for corners in file.corners(surface.first_index, surface.indices).as_chunks::<3>().0 {
                let [a, b, c] = corners.map(|corner| corner as usize);
                let mean = |k: usize| [a, b, c].iter().map(|i| f32::from(colors[*i][k])).sum::<f32>() / 765.;
                let own = material.color;
                let mut color = Color { r: own.r * mean(0), g: own.g * mean(1), b: own.b * mean(2), a: 1. };
                if let Some(picture) = picture {
                    let at: Vec2 = (uvs[a] + uvs[b] + uvs[c]) / 3.;
                    let side = |v: f32, size: u32| ((v.rem_euclid(1.) * size as f32) as u32).min(size - 1);
                    let texel = side(at.y, picture.height) * picture.width + side(at.x, picture.width);
                    let texel = &picture.texels[texel as usize * 4..][..3];
                    let part = |k: usize| f32::from(texel[k]) / 255.;
                    color = Color { r: color.r * part(0), g: color.g * part(1), b: color.b * part(2), a: 1. };
                }
                let area = (points[b] - points[a]).cross(points[c] - points[a]).length() * 0.5;
                let joint = skin.and_then(|first| Some(first + u32::from(bends.get(a)?.0[0]))).unwrap_or(whole);
                visit(index, color, area.max(1e-12), joint);
            }
        }
    }
}

/// The main colors of the pictures of a model, the largest first.
pub fn find(file: &Model, other: Option<&str>, library: &Library) -> Vec<Found> {
    struct Heap {
        color: Vec3,
        area: f64,
        joints: BTreeMap<u32, f64>,
    }
    let mut heaps: Vec<Heap> = Vec::new();
    faces(file, other, library, &mut |material, color, area, joint| {
        if file.materials[material].image.is_none() {
            return;
        }
        let own = seen(color);
        let near = heaps.iter().position(|heap| apart(seen(rgb(heap.color / heap.area)), own) < SAME);
        let heap = near.unwrap_or_else(|| {
            heaps.push(Heap { color: Vec3::ZERO, area: 0., joints: BTreeMap::new() });
            heaps.len() - 1
        });
        let heap = &mut heaps[heap];
        heap.area += area;
        heap.color += Vec3::new(color.r, color.g, color.b) * area;
        *heap.joints.entry(joint).or_default() += area;
    });
    let joints = file.joints();
    let whole: f64 = heaps.iter().map(|heap| heap.area).sum();
    let found = heaps.into_iter().map(|heap| {
        let joint = heap.joints.iter().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(joint, _)| *joint);
        let bone = joints.get(joint as usize).map_or("", |joint| &file.nodes[joint.node as usize].name);
        Found { color: rgb(heap.color / heap.area), share: heap.area / whole, bone: bone.to_owned() }
    });
    let mut found: Vec<Found> = found.collect();
    found.sort_by(|a, b| b.share.total_cmp(&a.share));
    found
}
fn rgb(v: Vec3) -> Color {
    Color { r: v.x, g: v.y, b: v.z, a: 1. }
}

/// What the colors of a model are, for `describe`.
pub fn describe(file: &Model, library: &Library) -> String {
    let found = find(file, None, library);
    let large = |one: &&Found| one.share > 0.001;
    let one = |one: &Found| {
        // What changes with a larger one unless it has a color of its own.
        let mut larger = found.iter().take_while(|other| !std::ptr::eq(*other, one));
        let shade = larger.find(|other| is_shade(seen(other.color), seen(one.color)));
        let shade = shade.map_or(String::new(), |other| format!(", a shade of {}", code(other.color)));
        format!("{} ({:.1}%, {}{shade})", code(one.color), one.share * 100., one.bone)
    };
    let list: Vec<String> = found.iter().filter(large).map(one).collect();
    if list.is_empty() {
        return String::new();
    }
    format!("colors of its pictures, for `look`: {}\n", list.join(", "))
}

/// The materials of a model in a look, in a model without anything else. With what is wrong with a color.
pub fn wear(name: &str, file: &Model, look: &Look, library: &Library) -> (Model, BTreeMap<String, Fault>) {
    let mut worn = Model::default();
    (worn.materials, worn.finishes) = (file.materials.clone(), file.finishes.clone());
    let mut faults = BTreeMap::new();
    let of_picture = |key: &str| key.starts_with('#') && Color::html_is_valid(key);
    let mut dyes: Vec<Dye> = Vec::new();
    if look.colors.keys().any(|key| of_picture(key)) {
        dyes = find(file, look.texture.as_deref(), library)
            .into_iter()
            .map(|found| Dye { of: found.color, change: None })
            .collect();
    }
    for (key, to) in &look.colors {
        let fault = |cause: String, fix: String| Fault::new(format!("`look` of `{name}`: {cause}")).fix(fix);
        if of_picture(key) {
            let from = seen(Color::html(key));
            let near = dyes.iter_mut().min_by(|a, b| apart(seen(a.of), from).total_cmp(&apart(seen(b.of), from)));
            match near {
                Some(dye) if apart(seen(dye.of), from) < 2. * SAME => dye.change = Some((dye.of, *to)),
                _ => {
                    let list: Vec<String> = dyes.iter().take(12).map(|dye| code(dye.of)).collect();
                    let fix = if list.is_empty() {
                        "name one of its materials instead, `describe` lists them".into()
                    } else {
                        format!("it has {}", list.join(", "))
                    };
                    faults.insert(key.clone(), fault(format!("its pictures have no color like `{key}`"), fix));
                }
            }
        } else if file.materials.iter().any(|material| material.name == *key) {
            paint(file, &mut worn, key, *to, look.texture.as_deref(), library);
        } else {
            let names = file.materials.iter().map(|material| material.name.as_str()).filter(|name| !name.is_empty());
            let advice = closest(key, names);
            let end = if advice.is_empty() { "" } else { "; " };
            let fix = format!("{advice}{end}or write a color of its picture such as `#da4045`, `describe` lists both");
            faults.insert(key.clone(), fault(format!("it has no material `{key}`"), fix));
        }
    }
    let named = dyes.clone();
    for dye in dyes.iter_mut().filter(|dye| dye.change.is_none()) {
        let shades = named.iter().filter(|other| other.change.is_some() && is_shade(seen(other.of), seen(dye.of)));
        let far = |other: &Dye| (seen(other.of)[0] - seen(dye.of)[0]).abs();
        dye.change = shades.min_by(|a, b| far(a).total_cmp(&far(b))).and_then(|other| other.change);
    }
    for material in &mut worn.materials {
        if let Some(image) = &mut material.image {
            if let Some(other) = &look.texture {
                image.clone_from(other);
            }
            if dyes.iter().any(|dye| dye.change.is_some()) {
                *image = write(image, &dyes);
            }
        }
        let tint = look.tint;
        let own = &mut material.color;
        (own.r, own.g, own.b, own.a) = (own.r * tint.r, own.g * tint.g, own.b * tint.b, own.a * tint.a);
    }
    (worn, faults)
}

/// Give all materials of a name a color. What a picture adds stays: light places are lighter than the color, and
/// dark ones darker.
fn paint(file: &Model, worn: &mut Model, name: &str, to: Color, other: Option<&str>, library: &Library) {
    let named = |material: &Material| material.name == name;
    let mut sums = vec![(Vec3::ZERO, 0.); file.materials.len()];
    if file.materials.iter().any(|material| named(material) && material.image.is_some()) {
        faces(file, other, library, &mut |material, color, area, _| {
            sums[material].0 += Vec3::new(color.r, color.g, color.b) * area;
            sums[material].1 += area;
        });
    }
    for (material, (sum, area)) in worn.materials.iter_mut().zip(sums).filter(|(material, _)| named(material)) {
        let own = material.color;
        // Black stays black in a picture, so more than this makes only noise.
        let part = |own: f32, mean: f32, to: f32| if area > 0. { own * (to / mean.max(0.02)).min(20.) } else { to };
        let mean = if area > 0. { sum / area } else { Vec3::ONE };
        material.color = Color {
            r: part(own.r, mean.x, to.r),
            g: part(own.g, mean.y, to.g),
            b: part(own.b, mean.z, to.b),
            a: own.a,
        };
    }
}

/// A picture with other colors has a name too, so that everything that has a texture can have such a one.
fn write(image: &str, dyes: &[Dye]) -> String {
    let mut name = image.to_owned();
    for dye in dyes {
        name += "\n";
        name += &dye.of.to_html(false);
        for color in dye.change.iter().flat_map(|(from, to)| [from, to]) {
            name += ">";
            name += &color.to_html(false);
        }
    }
    name
}

/// The file of such a name, and how its colors change.
pub fn read(name: &str) -> Option<(&str, Vec<Dye>)> {
    let (image, dyes) = name.split_once('\n')?;
    let one = |line: &str| {
        let mut colors = line.split('>').map(Color::html);
        Some(Dye { of: colors.next()?, change: colors.next().zip(colors.next()) })
    };
    Some((image, dyes.lines().filter_map(one).collect()))
}

/// Change texels of four bytes. Each belongs to the color that is nearest to it, and keeps its difference to that.
pub fn dye(texels: &mut [u8], dyes: &[Dye]) {
    let dyes: Vec<(Seen, Option<(Seen, Seen)>)> =
        dyes.iter().map(|dye| (seen(dye.of), dye.change.map(|(from, to)| (seen(from), seen(to))))).collect();
    // Such pictures have few colors, or neighbours have the same.
    let mut known: BTreeMap<[u8; 3], [u8; 3]> = BTreeMap::new();
    for [r, g, b, _] in texels.as_chunks_mut::<4>().0 {
        let new = known.entry([*r, *g, *b]).or_insert_with_key(|key| {
            let [r, g, b] = key.map(|v| f32::from(v) / 255.);
            let own = seen(Color { r, g, b, a: 1. });
            let near = dyes.iter().min_by(|a, b| apart(a.0, own).total_cmp(&apart(b.0, own)));
            let Some((_, Some((from, to)))) = near else { return *key };
            let light = own[0] / from[0].max(0.02);
            let keep = |k: usize| to[k] * light + own[k] - from[k] * light;
            let new = shown([to[0] * light, keep(1), keep(2)]);
            [new.r, new.g, new.b].map(|v| (v * 255.).round() as u8)
        });
        [*r, *g, *b] = *new;
    }
}

/// What tells one look of a model from another.
pub fn key(file: &str, look: &Look) -> String {
    format!("{file}\n{}", look.to_save())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dye_changes_one_color_with_all_its_shades() {
        let (red, blue) = (Color::html("#c04040"), Color::html("#3050a0"));
        let texel = |color: Color| [color.r8() as u8, color.g8() as u8, color.b8() as u8, 255];
        let dark = Color::html("#8c2c2c");
        let mut texels = [texel(red), texel(dark), texel(Color::html("#eabc92"))].concat();
        let dyes = [Dye { of: red, change: Some((red, blue)) }, Dye { of: Color::html("#eabc92"), change: None }];
        let name = write("a.png", &dyes);
        let (file, again) = read(&name).unwrap();
        assert_eq!((file, again.len()), ("a.png", 2));
        dye(&mut texels, &again);
        let near = |a: &[u8], b: Color| a.iter().zip(texel(b)).all(|(a, b)| a.abs_diff(b) <= 2);
        assert!(near(&texels[..4], blue), "{texels:?}");
        // A shade of red is a shade of blue now, and as much darker.
        let [r, g, b] = [texels[4], texels[5], texels[6]];
        assert!(b > g && g > r && b < 0xa0 && b > 0x58, "{texels:?}");
        assert!(near(&texels[8..], Color::html("#eabc92")), "{texels:?}");

        // Two shades of a cloak, and what is no shade of the other: skin and leather, steel and teeth.
        let shade = |a: &str, b: &str| is_shade(seen(Color::html(a)), seen(Color::html(b)));
        assert!(shade("#da4045", "#9b1e36") && shade("#43406a", "#6e699d"));
        assert!(!shade("#f4b38c", "#9f5e46") && !shade("#778185", "#e0e6e7"));
    }
}
