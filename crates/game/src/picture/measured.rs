//! The numbers behind a picture, with a name for each pixel.
//!
//! The graphics card tells how far away each pixel is. The surfaces of the stage are laid over that by hand, and a
//! pixel belongs to the one that lies where the card has drawn something. So holes, waves and simpler meshes far away
//! give no wrong names.
use super::{Composed, Values};
use crate::stage::{Shell, Stage};
use crate::view::Eye;
use agentengine_core::{Transform3D, Vec2, Vec3};
use agentengine_world::Entity;

pub(super) const NOBODY: u32 = u32::MAX;

/// What the solid surfaces of a picture are made of, and whose they are.
pub struct Measured {
    pub values: Values,
    /// The place in the items of the stage, for each pixel.
    pub(super) item: Vec<u32>,
    /// Another one that lies in the same plane and is seen from the same side.
    pub(super) rival: Vec<u32>,
    entities: Vec<Entity>,
    lens: Lens,
}

/// Enough to find the ray through a pixel.
#[derive(Clone, Copy)]
struct Lens {
    eye: Eye,
    /// Of the whole picture, and where this one begins in it.
    whole: [u32; 2],
    corner: [u32; 2],
    size: [u32; 2],
}

type V3 = [f64; 3];
/// In the picture, and how near it is: one over the distance, or the distance itself without perspective.
type Corner = [f64; 3];

pub(super) fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}
fn wide(v: Vec3) -> V3 {
    [v.x(), v.y(), v.z()]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
/// Not rounded on the way, or surfaces in one plane would not be in one.
fn placed(place: &Transform3D, p: Vec3) -> V3 {
    let (p, o) = (wide(p), wide(place.origin));
    std::array::from_fn(|i| dot(wide(place.basis.rows[i]), p) + o[i])
}

impl Lens {
    /// Every pixel of a surface, with its distance and whether its front is seen.
    fn cover(&self, shell: &Shell, mut visit: impl FnMut(usize, f64, bool)) {
        let place = self.eye.place.orthonormalized();
        let [rows, from] = [place.basis.transposed().rows.map(wide), [wide(place.origin), [0.; 3], [0.; 3]]];
        let points: Vec<V3> = shell
            .points
            .iter()
            .map(|p| {
                let at = placed(&shell.place, *p);
                let at = std::array::from_fn(|i| at[i] - from[0][i]);
                rows.map(|axis| dot(axis, at))
            })
            .collect();
        let ortho = self.eye.lens.ortho.map(f64::from);
        let near = f64::from(self.eye.lens.near);
        let [w, h] = self.whole.map(f64::from);
        let half = ortho.map_or_else(|| (f64::from(self.eye.lens.fov).to_radians() * 0.5).tan(), |height| height * 0.5);
        let corner = |p: V3| -> Corner {
            let by = h * 0.5 / half * if ortho.is_some() { 1. } else { -1. / p[2] };
            let at = [w * 0.5 + p[0] * by, h * 0.5 - p[1] * by];
            let near = if ortho.is_some() { -p[2] } else { -1. / p[2] };
            [at[0] - f64::from(self.corner[0]), at[1] - f64::from(self.corner[1]), near]
        };
        let mut one = |t: [V3; 3]| {
            let ahead = t.map(|p| -p[2] >= near);
            let mut shown = |t: [Corner; 3]| {
                fill(t, self.size, |pixel, near, front| {
                    visit(pixel, if ortho.is_some() { near } else { 1. / near }, front);
                });
            };
            if ahead == [true; 3] {
                shown(t.map(corner));
            } else if ahead != [false; 3] {
                let mut cut = Vec::with_capacity(4);
                for (p, q) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    if -p[2] >= near {
                        cut.push(corner(p));
                    }
                    if (-p[2] >= near) != (-q[2] >= near) {
                        let part = (-near - p[2]) / (q[2] - p[2]);
                        let mut at: V3 = std::array::from_fn(|i| p[i] + (q[i] - p[i]) * part);
                        at[2] = -near;
                        cut.push(corner(at));
                    }
                }
                (2..cut.len()).for_each(|i| shown([cut[0], cut[i - 1], cut[i]]));
            }
        };
        let get = |i: u32| points.get(i as usize).copied().unwrap_or_default();
        if shell.surface.indices.is_empty() {
            points.chunks_exact(3).for_each(|t| one([t[0], t[1], t[2]]));
        } else {
            shell.surface.indices.chunks_exact(3).for_each(|t| one([get(t[0]), get(t[1]), get(t[2])]));
        }
    }

    fn way(&self, pixel: usize) -> (Vec3, Vec3) {
        let [x, y] = [pixel % self.size[0] as usize, pixel / self.size[0] as usize];
        let at = |v: usize, corner: u32| v as f32 + 0.5 + corner as f32;
        let whole = Vec2::new(self.whole[0] as f32, self.whole[1] as f32);
        self.eye.ray(Vec2::new(at(x, self.corner[0]), at(y, self.corner[1])), whole)
    }
}

/// Every pixel whose middle lies in a triangle, row by row.
fn fill([a, b, c]: [Corner; 3], size: [u32; 2], mut visit: impl FnMut(usize, f64, bool)) {
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if area == 0. || !area.is_finite() {
        return;
    }
    let [w, h] = size.map(|side| side as usize);
    let clamp = |v: f64, most: usize| v.clamp(0., most as f64) as usize;
    let (low, high) = (a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
    // How much of the nearness of each corner a place has, as a number that grows evenly in both directions.
    let part = |p: Corner, q: Corner| {
        let (x, y) = (-(q[1] - p[1]) / area, (q[0] - p[0]) / area);
        [x, y, -x * p[0] - y * p[1]]
    };
    let parts = [part(b, c), part(c, a), part(a, b)];
    for row in clamp((low - 0.5).ceil(), h)..clamp((high - 0.5).floor() + 1., h) {
        let y = row as f64 + 0.5;
        let (mut left, mut right) = (0f64, w as f64);
        for [by, down, start] in parts {
            let here = down * y + start;
            if by > 0. {
                left = left.max(-here / by);
            } else if by < 0. {
                right = right.min(-here / by);
            } else if here < 0. {
                right = 0.;
            }
        }
        for column in clamp((left - 0.5).ceil(), w)..clamp((right - 0.5).floor() + 1., w) {
            let x = column as f64 + 0.5;
            let near = |i: usize, corner: Corner| (parts[i][0] * x + parts[i][1] * y + parts[i][2]) * corner[2];
            visit(row * w + column, near(0, a) + near(1, b) + near(2, c), area > 0.);
        }
    }
}

impl Measured {
    pub(super) fn new(values: Values, picture: &Seen, stage: &Stage) -> Self {
        let size = values.size;
        let (whole, corner) = picture.whole.unwrap_or((size, [0; 2]));
        let lens = Lens { eye: picture.eye, whole, corner, size };
        let far = lens.eye.place.origin.abs();
        let far = f64::from(far.x.max(far.y).max(far.z));
        let count = values.distance.len();
        let mut best = vec![(f64::INFINITY, 0f64, false); count];
        let (mut item, mut rival) = (vec![NOBODY; count], vec![NOBODY; count]);
        for shell in stage.surfaces().iter().filter(|shell| !shell.glass) {
            let owner = shell.owner as u32;
            lens.cover(shell, |pixel, distance, front| {
                let drawn = f64::from(values.distance[pixel]);
                let off = (distance - drawn).abs();
                // Leaves move in the wind, and a mesh is simpler when it is far away.
                if off > drawn * 0.01 + 0.002 {
                    return;
                }
                let (known, before, was_front) = best[pixel];
                // As far as numbers with 32 bits can tell two planes apart.
                let same = (distance - before).abs() <= distance * 2e-6 + far * 4e-7 + 1e-7;
                if item[pixel] == NOBODY || !same && off < known || same && front && !was_front {
                    best[pixel] = (off, distance, front);
                    (item[pixel], rival[pixel]) = (owner, NOBODY);
                } else if same && front && was_front && owner != item[pixel] {
                    rival[pixel] = owner;
                }
            });
        }
        let entities = stage.items.iter().map(|item| item.entity).collect();
        Self { values, item, rival, entities, lens }
    }

    /// Whose surface is at a pixel. Pixels go row by row from the top.
    pub fn entity(&self, pixel: usize) -> Option<Entity> {
        self.entities.get(*self.item.get(pixel)? as usize).copied()
    }
    /// Where the surface at a pixel is in the world. `None` for the sky.
    pub fn place(&self, pixel: usize) -> Option<Vec3> {
        let distance = f64::from(*self.values.distance.get(pixel)?);
        let (from, way) = self.lens.way(pixel);
        distance.is_finite().then(|| from + way * (distance / way.dot(self.lens.eye.ahead())))
    }
    /// From the eye through a pixel.
    pub fn way(&self, pixel: usize) -> Vec3 {
        self.lens.way(pixel).1
    }
    /// How often each item lies in the pixels that are `wanted`, also behind others.
    pub(super) fn times(&self, stage: &Stage, wanted: impl Fn(usize) -> bool) -> Vec<u32> {
        let mut times = vec![0; stage.items.len()];
        for shell in stage.surfaces() {
            self.lens.cover(&shell, |pixel, _, _| times[shell.owner] += u32::from(wanted(pixel)));
        }
        times
    }
}

/// From where a picture is seen, for whoever has it no more.
#[derive(Clone, Copy)]
pub(super) struct Seen {
    pub eye: Eye,
    pub whole: Option<([u32; 2], [u32; 2])>,
}
impl Seen {
    pub fn of(picture: &Composed) -> Option<Self> {
        let keep = picture.keep.map_or([0; 2], |(corner, _)| corner);
        let whole = picture.whole.map(|(whole, corner)| (whole, [corner[0] + keep[0], corner[1] + keep[1]]));
        Some(Self { eye: picture.eye?, whole })
    }
}
