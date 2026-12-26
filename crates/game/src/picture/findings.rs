//! What is wrong with the surfaces and the light of a picture, told from the numbers behind it.
//!
//! A false alarm costs more than silence: an agent repairs what was right. So each of these asks for much before it says
//! anything, and what can be meant like that is left out: things without light, glows, skies, glass, water, particles
//! and leaves with two sides.
use super::Pixels;
use super::measured::{Measured, NOBODY, vector};
use super::passes::Pass;
use crate::look::{Light, Material};
use crate::places::Places;
use crate::stage::{Item, Stage};
use agentengine_core::Vec3;
use agentengine_render::look;
use agentengine_world::{Entity, World};
use std::collections::BTreeMap;
use std::fmt;

/// A mistake that the numbers of a picture show.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// The pass in which it can be seen.
    pub pass: Pass,
    /// Whose fault it is. Empty for the whole picture.
    pub entity: String,
    /// Others with the same fault.
    pub others: Vec<String>,
    /// Of the picture, from 0 to 1.
    pub share: f64,
    pub what: String,
    pub fix: String,
}

impl Finding {
    /// Whether another view shows the same mistake. Of two that lie in one plane, each pair is one.
    pub(super) fn is_like(&self, other: &Self) -> bool {
        let is_same = (self.pass, &self.entity) == (other.pass, &other.entity);
        is_same && (self.pass != Pass::Depth || self.what == other.what)
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.pass.name())?;
        if !self.entity.is_empty() {
            write!(f, "`{}` ", self.entity)?;
        }
        write!(f, "{}, on {} of the picture", self.what, percent(self.share))?;
        match self.others.as_slice() {
            [] => {}
            [one] => write!(f, "; also `{one}`")?,
            [one, rest @ ..] => write!(f, "; also `{one}` and {} more", rest.len())?,
        }
        write!(f, ". Fix: {}", self.fix)
    }
}

pub(super) fn percent(share: f64) -> String {
    let percent = share * 100.;
    if percent < 9.95 { format!("{percent:.1} %") } else { format!("{percent:.0} %") }
}

/// A surface turned away from the eye by more than bumps do it.
const AWAY: f64 = -0.15;
/// Coal has 0.02 to 0.04, and fresh snow 0.8 to 0.9.
const DARK: f32 = 0.008;
const BRIGHT: f32 = 0.93;
/// From so many layers on a pixel costs too much.
pub(super) const LAYERS: u16 = 8;

/// All that is there to judge with.
pub(super) struct Judge<'a> {
    pub measured: &'a Measured,
    pub stage: &'a Stage,
    pub world: &'a World,
    pub places: &'a Places,
    pub weight: f64,
    /// The finished picture.
    pub shown: &'a Pixels,
}

/// What one entity has in a picture.
#[derive(Clone, Copy, Default)]
struct Count {
    /// Pixels that show it and take light.
    lit: u32,
    away: u32,
    dark: u32,
    bright: u32,
    /// Of the bright ones, those that are white in the finished picture.
    burnt: u32,
    /// Sum of its albedo.
    albedo: [f64; 3],
}

impl Judge<'_> {
    /// Of these passes, those with the largest part of the picture first.
    pub fn all(&self, passes: &[Pass]) -> Vec<Finding> {
        let has = |pass| passes.contains(&pass);
        let mut all = Vec::new();
        let counts = self.counts();
        if has(Pass::Normal) {
            all.extend(self.normals(&counts));
        }
        if has(Pass::Albedo) {
            all.extend(self.albedo(&counts));
        }
        if has(Pass::Roughness) {
            all.extend(self.roughness());
        }
        if has(Pass::Lighting) {
            all.extend(self.leaks());
        }
        if has(Pass::Depth) {
            all.extend(self.fights());
        }
        if has(Pass::Overdraw) {
            all.extend(self.overdraw());
        }
        all.sort_by(|a, b| b.share.total_cmp(&a.share));
        all
    }

    fn pixels(&self) -> f64 {
        self.measured.values.distance.len().max(1) as f64
    }
    fn item(&self, item: usize) -> &Item {
        &self.stage.items[item]
    }
    fn name(&self, item: usize) -> String {
        self.world.label(self.item(item).entity)
    }
    /// Whether light falls on it and its shader has told of it.
    fn is_lit(&self, pixel: usize) -> bool {
        self.measured.values.is[pixel] & (look::KNOWN | look::UNLIT) == look::KNOWN
    }

    fn counts(&self) -> Vec<Count> {
        let mut all = vec![Count::default(); self.stage.items.len()];
        let values = &self.measured.values;
        if values.is.is_empty() {
            return all;
        }
        for (pixel, item) in self.measured.item.iter().enumerate() {
            if *item == NOBODY || !self.is_lit(pixel) {
                continue;
            }
            let count = &mut all[*item as usize];
            count.lit += 1;
            let normal = vector(values.normal[pixel]);
            if values.is[pixel] & look::BOTH == 0 && normal.dot(self.measured.way(pixel)) > -AWAY {
                count.away += 1;
            }
            let albedo = values.albedo[pixel];
            (0..3).for_each(|i| count.albedo[i] += f64::from(albedo[i]));
            // Metal is dark or bright by what it mirrors, and what glows is seen by its glow.
            if values.surface[pixel][1] < 0.5 && values.is[pixel] & look::GLOWS == 0 {
                count.dark += u32::from(albedo.iter().all(|part| *part < DARK));
                if albedo.iter().all(|part| *part > BRIGHT) {
                    count.bright += 1;
                    count.burnt += u32::from(self.shown.rgba[pixel * 4..][..3].iter().all(|part| *part >= 245));
                }
            }
        }
        all
    }

    /// One finding for all with the same fault: the largest gives the name.
    fn together(
        &self,
        pass: Pass,
        mut who: Vec<(usize, u32)>,
        what: impl Fn(usize) -> String,
        fix: &str,
    ) -> Option<Finding> {
        who.sort_by_key(|(item, count)| (std::cmp::Reverse(*count), *item));
        let (first, _) = *who.first()?;
        let share = who.iter().map(|(_, count)| f64::from(*count)).sum::<f64>() / self.pixels();
        let mut others: Vec<String> = Vec::new();
        for name in who.iter().skip(1).map(|(item, _)| self.name(*item)) {
            if !others.contains(&name) {
                others.push(name);
            }
        }
        Some(Finding { pass, entity: self.name(first), others, share, what: what(first), fix: fix.into() })
    }

    fn normals(&self, counts: &[Count]) -> Option<Finding> {
        let least = self.pixels() * 0.0005;
        let bad = |one: &Count| one.away * 10 > one.lit * 3 && f64::from(one.away) > least.max(30.);
        let who = counts.iter().enumerate().filter(|(_, one)| bad(one)).map(|(i, one)| (i, one.away)).collect();
        let part = |item: usize| {
            let one = counts[item];
            let part = percent(f64::from(one.away) / f64::from(one.lit.max(1)));
            format!(
                "has normals that point away from the eye in {part} of what is seen of it, so it is lit from behind"
            )
        };
        self.together(
            Pass::Normal,
            who,
            part,
            "its mesh is inside out: turn its normals, or the order of the corners in its triangles",
        )
    }

    fn albedo(&self, counts: &[Count]) -> Vec<Finding> {
        let least = self.pixels() * 0.01;
        let some = |count: fn(&Count) -> u32| -> Vec<(usize, u32)> {
            let much = |one: &Count| count(one) * 2 > one.lit && f64::from(count(one)) > least;
            counts.iter().enumerate().filter(|(_, one)| much(one)).map(|(i, one)| (i, count(one))).collect()
        };
        let mean = |item: usize| {
            let one = counts[item];
            let mean = one.albedo.iter().sum::<f64>() / 3. / f64::from(one.lit.max(1));
            let shown = one.albedo.map(|part| (part / f64::from(one.lit.max(1))) as f32);
            (mean, hex(shown))
        };
        let dark = |item| {
            let (mean, color) = mean(item);
            format!("is darker than coal ({color}, albedo {mean:.3}), so no light shows its shape")
        };
        let bright = |item| {
            let (mean, color) = mean(item);
            format!("is brighter than snow ({color}, albedo {mean:.2}) and burns out to white in the light")
        };
        let fixes = [
            "a `color` from #202020 on; what shall be darkness gets `finish = \"Unshaded\"`",
            "a `color` up to #f0f0f0; what shall shine gets an `emission`",
        ];
        // White clouds and snow keep their shape as long as the light does not burn them out.
        let bright_ones = some(|one| if one.burnt * 5 > one.bright { one.bright } else { 0 });
        let dark = self.together(Pass::Albedo, some(|one| one.dark), dark, fixes[0]);
        dark.into_iter().chain(self.together(Pass::Albedo, bright_ones, bright, fixes[1])).collect()
    }

    /// Everything mirrors the light in the same way, whatever it is made of, because nobody has chosen how. One number
    /// that somebody has written everywhere can be a style.
    fn roughness(&self) -> Option<Finding> {
        let values = &self.measured.values;
        let mut kinds: BTreeMap<[i32; 2], u32> = BTreeMap::new();
        let mut colors: BTreeMap<[i32; 3], u32> = BTreeMap::new();
        let mut who: BTreeMap<u32, u32> = BTreeMap::new();
        let mut lit = 0;
        for pixel in (0..values.is.len()).filter(|pixel| self.is_lit(*pixel)) {
            lit += 1;
            let [rough, metal, _] = values.surface[pixel];
            *kinds.entry([rough, metal].map(|part| (part * 100.).round() as i32)).or_default() += 1;
            *colors.entry(values.albedo[pixel].map(|part| (part.max(0.).sqrt() * 12.) as i32)).or_default() += 1;
            *who.entry(self.measured.item[pixel]).or_default() += 1;
        }
        let ([rough, _], most) = kinds.into_iter().max_by_key(|(_, count)| *count)?;
        let large = |all: &mut dyn Iterator<Item = &u32>| all.filter(|count| **count * 100 > lit).count();
        let (things, colors) = (large(&mut who.values()), large(&mut colors.values()));
        let is_usual = rough == (Material::default().roughness * 100.).round() as i32;
        let is_flat = is_usual && most * 100 >= lit * 99 && f64::from(lit) > self.pixels() * 0.2;
        (is_flat && things >= 5 && colors >= 4).then(|| Finding {
            pass: Pass::Roughness,
            entity: String::new(),
            others: Vec::new(),
            share: f64::from(most) / self.pixels(),
            what: format!(
                "all {things} things that are seen have the usual roughness {:.2}, so wood, stone and cloth shine alike",
                f64::from(rough) / 100.
            ),
            fix: "give materials their own `roughness`: polished 0.2, painted 0.5, stone and cloth 0.9".into(),
        })
    }

    /// Two in one plane, of which each pixel shows another one.
    fn fights(&self) -> Vec<Finding> {
        let mut pairs: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for (one, other) in self.measured.item.iter().zip(&self.measured.rival) {
            if *other != NOBODY {
                *pairs.entry((*one.min(other), *one.max(other))).or_default() += 1;
            }
        }
        let look = |item: u32| self.world.get::<Material>(self.item(item as usize).entity);
        let mut found: Vec<(Finding, String)> = Vec::new();
        for ((one, other), count) in pairs {
            let share = f64::from(count) / self.pixels();
            // Nobody sees which of two equal ones is in front.
            if share < 0.001 || look(one) == look(other) {
                continue;
            }
            let (one, other) = (self.name(one as usize), self.name(other as usize));
            let finding = Finding {
                pass: Pass::Depth,
                what: format!("and `{other}` lie in the same plane, so they flicker through each other"),
                fix: format!("move `{other}` by 0.01 m towards the eye, or cut away what lies below it"),
                entity: one,
                others: Vec::new(),
                share,
            };
            found.push((finding, other));
        }
        found.sort_by(|(a, _), (b, _)| b.share.total_cmp(&a.share));
        if found.len() > 3 {
            let rest = found.split_off(3);
            let last = &mut found[2].0;
            last.share += rest.iter().map(|(one, _)| one.share).sum::<f64>();
            // The first of each pair can be the same floor.
            last.others = rest.into_iter().map(|(_, other)| other).collect();
        }
        found.into_iter().map(|(one, _)| one).collect()
    }

    fn overdraw(&self) -> Option<Finding> {
        let layers = &self.measured.values.layers;
        let much = layers.iter().filter(|count| **count >= LAYERS).count();
        let share = much as f64 / self.pixels();
        if share < 0.1 {
            return None;
        }
        let times = self.measured.times(self.stage, |pixel| layers[pixel] >= LAYERS);
        let mean = layers.iter().map(|count| f64::from(*count)).sum::<f64>() / self.pixels();
        let mut who: Vec<(usize, u32)> = times.into_iter().enumerate().filter(|(_, count)| *count > 0).collect();
        who.sort_by_key(|(item, count)| (std::cmp::Reverse(*count), *item));
        let (first, count) = *who.first()?;
        Some(Finding {
            pass: Pass::Overdraw,
            entity: self.name(first),
            others: who.iter().skip(1).take(4).map(|(item, _)| self.name(*item)).collect(),
            share,
            what: format!(
                "lies {:.1} times over each other where {LAYERS} layers and more are drawn (all of the picture has {mean:.1})",
                f64::from(count) / much as f64
            ),
            fix: "fewer and larger surfaces with holes or glass, or show them only nearby".into(),
        })
    }

    /// Lamps without shadows whose light comes through something as large as a wall.
    fn leaks(&self) -> Vec<Finding> {
        let values = &self.measured.values;
        let walls = Walls::of(self.stage);
        if walls.triangles.is_empty() || values.light.is_empty() {
            return Vec::new();
        }
        let [w, h] = values.size.map(|side| side as usize);
        let lamps: Vec<(Entity, &Light)> =
            self.stage.lamps().filter(|(_, light)| !light.shadow && light.energy > 0. && light.range > 0.).collect();
        // So many places that nobody has to wait for them.
        let step = ((w * h) as f64 / 4000.).sqrt().ceil() as usize;
        let mut seen = 0u32;
        // The lit pixels through walls of each lamp, and through which.
        let mut through: Vec<BTreeMap<usize, u32>> = vec![BTreeMap::new(); lamps.len()];
        for pixel in (step / 2..h).step_by(step).flat_map(|y| (step / 2..w).step_by(step).map(move |x| y * w + x)) {
            seen += 1;
            let Some(at) = self.measured.place(pixel).filter(|_| self.is_lit(pixel)) else { continue };
            let normal = vector(values.normal[pixel]);
            let all = brightness(values.light[pixel]);
            for ((entity, light), through) in lamps.iter().zip(&mut through) {
                let place = self.places.global(self.world, *entity, self.weight).orthonormalized();
                let to = place.origin - at;
                let part = arrives(light, to, normal, place.basis * Vec3::FORWARD);
                // It has to be a good part of what is seen there, and to be seen. More than is seen there did not arrive.
                if part < 0.05 || part < all * 0.5 || part > all * 1.25 + 0.05 {
                    continue;
                }
                if let Some(wall) = walls.between(at + normal * 0.02, place.origin) {
                    *through.entry(wall).or_default() += 1;
                }
            }
        }
        let mut found = Vec::new();
        for ((entity, _), through) in lamps.iter().zip(through) {
            let count: u32 = through.values().sum();
            let share = f64::from(count) / f64::from(seen.max(1));
            let Some((wall, _)) = through.into_iter().max_by_key(|(_, count)| *count).filter(|_| share > 0.03) else {
                continue;
            };
            found.push(Finding {
                pass: Pass::Lighting,
                entity: self.world.label(*entity),
                others: Vec::new(),
                share,
                what: format!("shines through `{}`, because it casts no shadows", self.name(wall)),
                fix: "`shadow = true` on the light, a `range` that ends there, or another place if it is on the wrong side".into(),
            });
        }
        found
    }
}

/// As a color in a file.
fn hex(linear: [f32; 3]) -> String {
    let [r, g, b] = linear.map(|part| (super::passes::encoded(part) * 255.).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn brightness([r, g, b]: [f32; 3]) -> f64 {
    f64::from(r) * 0.2126 + f64::from(g) * 0.7152 + f64::from(b) * 0.0722
}

/// How bright a lamp makes a white surface, as `include/lighting.wgsl` does it.
pub(super) fn arrives(light: &Light, to: Vec3, normal: Vec3, forward: Vec3) -> f64 {
    let distance = to.length();
    let near = (distance / f64::from(light.range)).powi(2);
    let near = (1. - near * near).max(0.);
    let way = to * (1. / distance.max(1e-6));
    let mut strength = near * near / distance.max(1e-4) * normal.dot(way).max(0.);
    if let Some(degrees) = light.spot {
        let cone = f64::from(degrees.clamp(1., 89.)).to_radians().cos();
        let inside = (-way).dot(forward).max(cone);
        strength *= 1. - ((1. - inside) / (1. - cone)).max(1e-4).powf(1. / 0.6);
    }
    let color = light.color.srgb_to_linear();
    brightness([color.r, color.g, color.b]) * f64::from(light.energy) * strength
}

/// The item, its triangles, and the box around them.
struct Wall {
    owner: usize,
    range: std::ops::Range<usize>,
    around: agentengine_core::Aabb,
    /// The axis across it, and the middle on that.
    middle: Option<(usize, f32)>,
}
/// The triangles of all that is as large and as flat as a wall.
struct Walls {
    triangles: Vec<[Vec3; 3]>,
    items: Vec<Wall>,
}
impl Walls {
    fn of(stage: &Stage) -> Self {
        /// Metres that two of its sides have at least. The third is much shorter.
        const LARGE: f32 = 2.;
        /// More metres than that are no wall.
        const THICK: f32 = 1.5;
        /// More triangles are no wall but a landscape or a figure.
        const MANY: usize = 60_000;
        let mut all = Self { triangles: Vec::new(), items: Vec::new() };
        for shell in stage.surfaces().iter().filter(|shell| !shell.glass) {
            let points: Vec<Vec3> = shell.points.iter().map(|p| shell.place * *p).collect();
            let Some(around) =
                points.iter().copied().map(|p| agentengine_core::Aabb::new(p, Vec3::ZERO)).reduce(|a, b| a.merge(b))
            else {
                continue;
            };
            let sides = around.size.to_array();
            let mut size = sides;
            size.sort_by(f32::total_cmp);
            let indices = shell.surface.lods.last().map_or(&shell.surface.indices, |lod| &lod.indices);
            let count = if indices.is_empty() { points.len() } else { indices.len() } / 3;
            if size[1] < LARGE || size[0] > size[1] * 0.35 || count > MANY {
                continue;
            }
            let start = all.triangles.len();
            let get = |i: u32| points.get(i as usize).copied().unwrap_or_default();
            if indices.is_empty() {
                all.triangles.extend(points.as_chunks::<3>().0);
            } else {
                all.triangles.extend(indices.as_chunks::<3>().0.iter().map(|t| t.map(get)));
            }
            let across = (0..3).min_by(|a, b| sides[*a].total_cmp(&sides[*b])).unwrap_or(0);
            // Land has hills and no middle.
            let middle = (size[0] < THICK).then(|| (across, around.get_center().to_array()[across]));
            all.items.push(Wall { owner: shell.owner, range: start..all.triangles.len(), around, middle });
        }
        all
    }
    /// Which one is between a surface and a lamp. What the lamp hangs on or stands in is its housing.
    fn between(&self, from: Vec3, lamp: Vec3) -> Option<usize> {
        /// From the lamp to the plane of a wall, in metres.
        const HOUSING: f64 = 0.4;
        let way = lamp - from;
        let hits = |[a, b, c]: &[Vec3; 3]| {
            let (e, f) = (*b - *a, *c - *a);
            let across = way.cross(f);
            let area = e.dot(across);
            if area.abs() < 1e-12 {
                return false;
            }
            let to = from - *a;
            let u = to.dot(across) / area;
            let over = to.cross(e);
            let (v, along) = (way.dot(over) / area, f.dot(over) / area);
            let is_hit = u >= 0. && v >= 0. && u + v <= 1. && along > 0. && along < 1.;
            is_hit && (lamp - *a).dot(e.cross(f).normalized()).abs() > HOUSING
        };
        let meets = |wall: &Wall| {
            // The ledge of a wall keeps light from the same wall, and that is a small mistake.
            if let Some((axis, middle)) = wall.middle
                && (from.to_array()[axis] < middle) == (lamp.to_array()[axis] < middle)
            {
                return false;
            }
            let (low, high) = (wall.around.position.to_array(), wall.around.end().to_array());
            let (start, way) = (from.to_array(), way.to_array());
            let (mut enter, mut leave) = (0f32, 1f32);
            for i in 0..3 {
                if way[i].abs() < 1e-9 {
                    if start[i] < low[i] - 0.01 || start[i] > high[i] + 0.01 {
                        return false;
                    }
                    continue;
                }
                let (a, b) = ((low[i] - 0.01 - start[i]) / way[i], (high[i] + 0.01 - start[i]) / way[i]);
                (enter, leave) = (enter.max(a.min(b)), leave.min(a.max(b)));
            }
            enter <= leave
        };
        let mut found = self.items.iter().filter(|wall| meets(wall));
        found.find(|wall| self.triangles[wall.range.clone()].iter().any(hits)).map(|wall| wall.owner)
    }
}
