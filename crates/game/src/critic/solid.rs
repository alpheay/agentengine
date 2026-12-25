//! The surfaces of one picture, put in order, so that many questions about them have quick answers: a forest has
//! millions of triangles, and hardly any of them is near.
use crate::stage::{Shell, Stage};
use agentengine_core::{Aabb, Transform3D, Vec3};
use agentengine_world::Entity;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// An entity with more surfaces than this is a wood or a meadow, whose trees stand apart from each other.
const WOOD: usize = 64;
/// What is nearer to a surface than this many metres is at it, and not behind it.
const SKIN: f64 = 0.03;
/// Metres of the cells in which places are looked for.
const CELL: f32 = 1.;

/// Surfaces that belong together: a thing, or one tree of a wood.
struct Solid {
    owner: usize,
    around: Aabb,
    shells: Vec<usize>,
}

pub struct Solids<'a> {
    stage: &'a Stage,
    shells: Vec<Shell<'a>>,
    all: Vec<Solid>,
}

/// Where the ground is asked for: straight below a place, not deeper than this.
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    pub from: Vec3,
    pub depth: f64,
}

fn bounds(points: &[Vec3]) -> Option<Aabb> {
    let first = Aabb::new(*points.first()?, Vec3::ZERO);
    Some(points.iter().fold(first, |all, point| all.expand(*point)))
}

fn triangles(shell: &Shell, mut each: impl FnMut(Vec3, Vec3, Vec3)) {
    let get = |i: u32| shell.points.get(i as usize).copied().unwrap_or_default();
    if shell.surface.indices.is_empty() {
        shell.points.as_chunks::<3>().0.iter().for_each(|[a, b, c]| each(*a, *b, *c));
    } else {
        shell.surface.indices.as_chunks::<3>().0.iter().for_each(|[a, b, c]| each(get(*a), get(*b), get(*c)));
    }
}

/// Directions to all sides, none of them along an edge. Those upwards come first: most of what is open has no roof.
fn ways() -> Vec<Vec3> {
    let mut all = Vec::new();
    for y in [1., 0., -1.] {
        for x in [-1., 0., 1.] {
            for z in [-1., 0., 1.] {
                if (x, y, z) != (0., 0., 0.) {
                    all.push(Vec3::new(x + 0.137, y - 0.071, z + 0.043).normalized());
                }
            }
        }
    }
    all
}

impl<'a> Solids<'a> {
    pub fn of(stage: &'a Stage) -> Self {
        let shells = stage.surfaces();
        let mut counts = vec![0_usize; stage.items.len()];
        shells.iter().for_each(|shell| counts[shell.owner] += 1);
        // Trees share their meshes.
        let mut known: BTreeMap<*const Vec3, Option<Aabb>> = BTreeMap::new();
        let mut places: BTreeMap<(usize, [u32; 3]), usize> = BTreeMap::new();
        let mut all: Vec<Solid> = Vec::new();
        for (i, shell) in shells.iter().enumerate() {
            let own = match &shell.points {
                Cow::Borrowed(points) => *known.entry(points.as_ptr()).or_insert_with(|| bounds(points)),
                Cow::Owned(points) => bounds(points),
            };
            let Some(own) = own else { continue };
            let around = crate::stage::around(shell.place, own);
            let at = if counts[shell.owner] > WOOD { shell.place.origin.to_array().map(f32::to_bits) } else { [0; 3] };
            match places.get(&(shell.owner, at)) {
                Some(place) => {
                    let solid: &mut Solid = &mut all[*place];
                    solid.around = solid.around.merge(around);
                    solid.shells.push(i);
                }
                None => {
                    places.insert((shell.owner, at), all.len());
                    all.push(Solid { owner: shell.owner, around, shells: vec![i] });
                }
            }
        }
        Self { stage, shells, all }
    }

    /// The first thing that is closed around a place. Seen from inside, all its surfaces show their back, or those in
    /// this part of all directions: many models have no bottom.
    pub fn inside(&self, at: Vec3, part: f64, without: &dyn Fn(Entity) -> bool) -> Option<Entity> {
        let near = self.all.iter().filter(|solid| {
            let item = &self.stage.items[solid.owner];
            !item.flat && solid.around.grow(-0.01).has_point(at) && !without(item.entity)
        });
        let ways = ways();
        let allowed = ((1. - part) * ways.len() as f64) as usize;
        for solid in near {
            let mut shells: Vec<(&Shell, Transform3D)> = Vec::new();
            for shell in solid.shells.iter().map(|i| &self.shells[*i]).filter(|shell| !shell.glass) {
                shells.push((shell, shell.place.affine_inverse()));
            }
            let (mut open, mut deep) = (0, true);
            for way in &ways {
                match Self::behind(&shells, at, *way) {
                    Some(far) => deep &= far >= SKIN,
                    None => open += 1,
                }
                if open > allowed || !deep {
                    break;
                }
            }
            if open <= allowed && deep {
                return Some(self.stage.items[solid.owner].entity);
            }
        }
        None
    }

    /// How far away the nearest surface in this direction is, if it is seen from behind.
    fn behind(shells: &[(&Shell, Transform3D)], at: Vec3, way: Vec3) -> Option<f64> {
        let mut nearest: Option<(f64, bool)> = None;
        for (shell, back) in shells {
            // In the space of the mesh, where lengths along the ray stay as they are.
            let (start, way) = (*back * at, back.basis * way);
            triangles(shell, |a, b, c| {
                let (e, f) = (b - a, c - a);
                let across = way.cross(f);
                let area = e.dot(across);
                if area.abs() < 1e-12 {
                    return;
                }
                let to = start - a;
                let u = to.dot(across) / area;
                if !(0. ..=1.).contains(&u) {
                    return;
                }
                let over = to.cross(e);
                let (v, along) = (way.dot(over) / area, f.dot(over) / area);
                if v >= 0. && u + v <= 1. && along > 0. && nearest.is_none_or(|(old, _)| along < old) {
                    // The front of a triangle is where its corners go round with the clock. A place that mirrors turns
                    // the way with it, so nothing changes here.
                    nearest = Some((along, area > 0.));
                }
            });
        }
        nearest.filter(|(_, back)| *back).map(|(far, _)| far)
    }

    /// The points of some items that are not higher than this.
    pub fn points_below(&self, owners: &[usize], height: f32) -> Vec<Vec3> {
        let own = self.shells.iter().filter(|shell| owners.contains(&shell.owner));
        own.flat_map(|shell| shell.points.iter().map(|point| shell.place * *point))
            .filter(|point| point.y <= height)
            .collect()
    }

    /// How high the ground is below each of the places. `skips` says that an item does not count for one of them.
    pub fn grounds(&self, asked: &[Asked], skips: &dyn Fn(usize, usize) -> bool) -> Vec<Option<f64>> {
        let mut best: Vec<Option<f64>> = vec![None; asked.len()];
        let cell = |x: f32, z: f32| [(x / CELL).floor() as i32, (z / CELL).floor() as i32];
        for solid in &self.all {
            let (low, high) = (solid.around.position, solid.around.end());
            let below = |i: &usize| {
                let Asked { from, depth } = asked[*i];
                from.x >= low.x - 0.01
                    && from.z >= low.z - 0.01
                    && from.x <= high.x + 0.01
                    && from.z <= high.z + 0.01
                    && f64::from(low.y) <= f64::from(from.y)
                    && f64::from(high.y) + 0.01 >= f64::from(from.y) - depth
                    && !skips(*i, solid.owner)
            };
            let mut cells: BTreeMap<[i32; 2], Vec<usize>> = BTreeMap::new();
            for i in (0..asked.len()).filter(below) {
                cells.entry(cell(asked[i].from.x, asked[i].from.z)).or_default().push(i);
            }
            if cells.is_empty() {
                continue;
            }
            for shell in solid.shells.iter().map(|i| &self.shells[*i]) {
                let points: Vec<Vec3> = shell.points.iter().map(|point| shell.place * *point).collect();
                let whole = Shell { points: Cow::Owned(points), ..*shell };
                triangles(&whole, |a, b, c| {
                    let first = cell(a.x.min(b.x).min(c.x), a.z.min(b.z).min(c.z));
                    let last = cell(a.x.max(b.x).max(c.x), a.z.max(b.z).max(c.z));
                    for (at, places) in cells.range(first..=last) {
                        if at[1] < first[1] || at[1] > last[1] {
                            continue;
                        }
                        for i in places {
                            let Asked { from, depth } = asked[*i];
                            // Seen from above it is a triangle in the plane.
                            let (e, f, to) = (b - a, c - a, from - a);
                            let area = e.x() * f.z() - e.z() * f.x();
                            if area.abs() < 1e-9 {
                                continue;
                            }
                            let u = (to.x() * f.z() - to.z() * f.x()) / area;
                            let v = (e.x() * to.z() - e.z() * to.x()) / area;
                            if u >= 0. && v >= 0. && u + v <= 1. {
                                let height = a.y() + e.y() * u + f.y() * v;
                                let fits = height <= from.y() && height >= from.y() - depth;
                                if fits && best[*i].is_none_or(|old| height > old) {
                                    best[*i] = Some(height);
                                }
                            }
                        }
                    }
                });
            }
        }
        best
    }
}
