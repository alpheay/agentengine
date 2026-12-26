//! Coarser versions of heavy surfaces, made while cooking.
//!
//! A level has no vertices of its own. Edge after edge shrinks into one of its ends, the one that is missed least
//! first. What a step costs is a length: how far the surface moves (the quadrics of Garland and Heckbert), how far a
//! picture slides on it, and how far a shade of the normals or colors moves (those of Hoppe). A surface with bones must
//! also be right with all of its joints bent.
//!
//! Only `+ - * /`, square roots and comparisons decide. IEEE 754 defines each of them to the last bit and Rust never
//! joins two of them, so every computer makes the same levels. Keep it so: no `mul_add`, no `powi`, nothing of
//! `libm`, and no result that depends on how many threads there are.
use crate::model::{Lod, Model, Surface};
use agentengine_core::{Basis, Transform3D, Vec3, jobs};
use std::collections::HashMap;

/// A file with fewer triangles than this is drawn as it is.
pub(crate) const LIMIT: u32 = 10_000;
/// Triangles of a surface that is worth the effort, in a heavy file and in one whose rule asks for levels.
const WORTH: [u32; 2] = [256, 32];
/// Triangles of a surface without levels that are worth a note.
const NOTED: u32 = 2000;
/// How far a level may be off, in sizes of the surface. They come into use when it is about 500, 125 and 32 pixels
/// large.
const STEPS: [f64; 3] = [1. / 1000., 1. / 250., 1. / 64.];
/// A level needs fewer triangles than this share of the one before.
const GAIN: f64 = 0.7;
/// What a wrong normal or color weighs, as a length for each length it is seen on.
const NORMAL: f64 = 0.5;
const COLOR: f64 = 1.;
/// How much a picture may slide on a surface whose material has none: a game may still give it one.
const UNUSED: f64 = 0.25;
/// An open edge is seen before the sky, a seam or a fold only before the surface itself.
const BORDER: f64 = 10.;
const SEAM: f64 = 1.;
/// What a wrong place in another pose weighs. Every step moves a point there too, so less than in the first one.
const POSE: f64 = 0.5;
/// Pieces that are smaller than the error go, but no more of the surface than this. Leaves are small and make a tree.
const CRUMBS: f64 = 0.02;
/// A level with less than this share of the surface is no level: a crown of leaves would grow thin.
const THIN: f64 = 0.75;
/// Work is split into parts of this many, whatever the number of threads.
const PART: usize = 2048;

type P = [f64; 3];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn times(a: P, by: f64) -> P {
    a.map(|n| n * by)
}
/// `f64::max` may give either zero.
fn larger(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// The sum of squared distances to planes, each with a weight.
#[derive(Clone, Copy, Default)]
struct Planes {
    square: [f64; 6],
    line: P,
    rest: f64,
    weight: f64,
}

impl Planes {
    fn one(n: P, d: f64, w: f64) -> Self {
        let [x, y, z] = n;
        Self {
            square: [x * x * w, y * y * w, z * z * w, x * y * w, x * z * w, y * z * w],
            line: times(n, d * w),
            rest: d * d * w,
            weight: w,
        }
    }

    fn add(&mut self, more: &Self) {
        (0..6).for_each(|i| self.square[i] += more.square[i]);
        (0..3).for_each(|i| self.line[i] += more.line[i]);
        self.rest += more.rest;
        self.weight += more.weight;
    }

    fn at(&self, [x, y, z]: P) -> f64 {
        let s = &self.square;
        let square = x * x * s[0] + y * y * s[1] + z * z * s[2] + 2. * (x * y * s[3] + x * z * s[4] + y * z * s[5]);
        square + 2. * dot(self.line, [x, y, z]) + self.rest
    }
}

/// The faces around each place.
struct Rings {
    first: Vec<u32>,
    faces: Vec<u32>,
}

impl Rings {
    fn new(faces: &[[u32; 3]], place: &[u32], places: usize) -> Self {
        let mut first = vec![0; places + 1];
        let corners = || faces.iter().flatten().map(|v| place[*v as usize] as usize);
        corners().for_each(|p| first[p + 1] += 1);
        (0..places).for_each(|p| first[p + 1] += first[p]);
        let (mut next, mut list) = (first.clone(), vec![0; faces.len() * 3]);
        for (i, p) in corners().enumerate() {
            list[next[p] as usize] = (i / 3) as u32;
            next[p] += 1;
        }
        Self { first, faces: list }
    }

    fn of(&self, place: u32) -> &[u32] {
        &self.faces[self.first[place as usize] as usize..self.first[place as usize + 1] as usize]
    }
}

/// A surface while it shrinks. A *place* is a point in space, and its *vertices* differ in the normal, the picture
/// or something else.
struct Shape {
    /// Of each place, in sizes of the surface.
    at: Vec<P>,
    place: Vec<u32>,
    /// The vertex of the file that each vertex is.
    source: Vec<u32>,
    faces: Vec<[u32; 3]>,
    fixed: Vec<bool>,
    planes: Vec<Planes>,
    /// What each vertex has besides its place: `slides` lengths, for pictures and the bent pose, then normals and
    /// colors.
    values: Vec<f64>,
    each: usize,
    slides: usize,
    /// How the values change over the surface around a vertex, as [`Planes`] of both kinds and a slope for each.
    base: Vec<[Planes; 2]>,
    slopes: Vec<[f64; 4]>,
    /// Where each place is with all joints bent, or nothing without bones.
    bent: Vec<P>,
    /// Offsets of morph targets, in sizes of the surface, `targets` for each vertex.
    morphs: Vec<P>,
    targets: usize,
    /// How far morph targets already move a vertex to another point than before.
    drift: Vec<f64>,
    /// Where each place went. `GONE` with a piece that was too small.
    home: Vec<u32>,
    /// The squared length of the worst that the distance does not see: what a step has cost, or a piece that is gone.
    worst: f64,
}

const GONE: u32 = u32::MAX;

/// One place that goes into another.
struct Step {
    cost: f64,
    from: u32,
    to: u32,
}

/// The place next to one, and in how many faces it comes after and before it.
type Near = Vec<(u32, u32, u32)>;

impl Shape {
    /// The corners of a face from the one at `place`.
    fn turned(&self, face: u32, place: u32) -> [u32; 3] {
        let [a, b, c] = self.faces[face as usize];
        if self.place[a as usize] == place {
            [a, b, c]
        } else if self.place[b as usize] == place {
            [b, c, a]
        } else {
            [c, a, b]
        }
    }

    fn point(&self, vertex: u32) -> P {
        self.at[self.place[vertex as usize] as usize]
    }

    /// Twice the area of a face, along its normal.
    fn normal(&self, face: [u32; 3]) -> P {
        let [a, b, c] = face.map(|v| self.point(v));
        cross(sub(b, a), sub(c, a))
    }

    fn area(&self) -> f64 {
        self.faces.iter().map(|face| self.normal(*face)).map(|n| dot(n, n).sqrt() * 0.5).fold(0., |a, b| a + b)
    }

    fn near(&self, rings: &Rings, place: u32) -> Near {
        let mut near: Near = Vec::with_capacity(8);
        let mut note = |other: u32, out: u32| {
            let known = near.iter().position(|n| n.0 == other).unwrap_or_else(|| {
                near.push((other, 0, 0));
                near.len() - 1
            });
            near[known].1 += out;
            near[known].2 += 1 - out;
        };
        for face in rings.of(place) {
            let [_, a, b] = self.turned(*face, place);
            note(self.place[a as usize], 1);
            note(self.place[b as usize], 0);
        }
        near
    }

    /// Measure the surface as it is before the first step.
    fn weigh(&mut self) {
        let rings = Rings::new(&self.faces, &self.place, self.at.len());
        self.planes = vec![Planes::default(); self.at.len()];
        self.base = vec![[Planes::default(); 2]; self.place.len()];
        self.slopes = vec![[0.; 4]; self.values.len()];
        for face in &self.faces {
            let normal = self.normal(*face);
            let square = dot(normal, normal);
            if square <= 0. {
                continue;
            }
            let [a, b, c] = face.map(|v| self.point(v));
            let (length, area) = (square.sqrt(), square.sqrt() * 0.5);
            let n = times(normal, 1. / length);
            let plane = Planes::one(n, -dot(n, a), area);
            face.iter().for_each(|v| self.planes[self.place[*v as usize] as usize].add(&plane));
            // The slope of something that is 1 at one corner and 0 at the others.
            let (u, v) = (cross(sub(c, a), normal), cross(normal, sub(b, a)));
            let mut base = [Planes::default(); 2];
            for k in 0..self.each {
                let [x, y, z] = face.map(|v| self.values[v as usize * self.each + k]);
                let slope: P = std::array::from_fn(|i| ((y - x) * u[i] + (z - x) * v[i]) / square);
                let (rest, weight) = (x - dot(slope, a), area / 3.);
                base[usize::from(k >= self.slides)].add(&Planes::one(slope, rest, weight));
                for v in face {
                    let own = &mut self.slopes[*v as usize * self.each + k];
                    (0..3).for_each(|i| own[i] += slope[i] * weight);
                    own[3] += rest * weight;
                }
            }
            for v in face {
                for (own, mut more) in self.base[*v as usize].iter_mut().zip(base) {
                    // The area counts once and not for each value.
                    more.weight = area / 3.;
                    own.add(&more);
                }
            }
        }
        for place in 0..self.at.len() as u32 {
            for face in rings.of(place) {
                let [v, a, _] = self.turned(*face, place);
                let other = self.place[a as usize];
                let mut behind = rings.of(other).iter().map(|f| self.turned(*f, other));
                let behind = behind.rfind(|f| self.place[f[1] as usize] == place);
                let normal = self.normal(self.faces[*face as usize]);
                let weight = match behind {
                    None => BORDER,
                    Some(f) if f[0] != a || f[1] != v || dot(normal, self.normal(f)) < 0. => SEAM,
                    Some(_) => continue,
                };
                let edge = sub(self.point(a), self.point(v));
                let side = cross(edge, normal);
                let length = dot(side, side).sqrt();
                if length > 0. {
                    let side = times(side, 1. / length);
                    let plane = Planes::one(side, -dot(side, self.point(v)), weight * dot(edge, edge));
                    self.planes[place as usize].add(&plane);
                    self.planes[other as usize].add(&plane);
                }
            }
        }
    }

    /// Which vertex takes the place of each one at `from`, if there is exactly one for each.
    fn pairs(&self, ring: &[u32], from: u32, to: u32, pairs: &mut Vec<(u32, u32)>) -> bool {
        pairs.clear();
        for face in ring {
            let [v, a, b] = self.turned(*face, from);
            let next = [a, b].into_iter().find(|x| self.place[*x as usize] == to);
            match (pairs.iter_mut().find(|pair| pair.0 == v), next) {
                (None, next) => pairs.push((v, next.unwrap_or(GONE))),
                (Some(pair), Some(next)) if pair.1 == GONE => pair.1 = next,
                (Some(pair), Some(next)) if pair.1 != next => return false,
                _ => {}
            }
        }
        pairs.iter().all(|pair| pair.1 != GONE)
    }

    /// How far one vertex is off when another takes its place: the squared length for what is seen on the surface,
    /// and the length for what moves it.
    fn miss(&self, from: u32, to: u32) -> (f64, f64) {
        let (v, x) = (from as usize, to as usize);
        let point = self.point(to);
        let base = &self.base[v];
        let mut miss = [base[0].at(point), base[1].at(point)];
        for k in 0..self.each {
            let (value, s) = (self.values[x * self.each + k], &self.slopes[v * self.each + k]);
            let kind = usize::from(k >= self.slides);
            miss[kind] += value * value * base[kind].weight - 2. * value * (dot([s[0], s[1], s[2]], point) + s[3]);
        }
        let slide = if base[0].weight > 0. { larger(miss[0], 0.) / base[0].weight } else { 0. };
        let targets = (0..self.targets).map(|t| {
            let d = sub(self.morphs[v * self.targets + t], self.morphs[x * self.targets + t]);
            dot(d, d)
        });
        (slide + larger(miss[1], 0.), targets.fold(0., larger).sqrt())
    }

    /// The step that costs least for one place, if there is one below `most`.
    fn step(&self, rings: &Rings, from: u32, most: f64) -> Option<Step> {
        let ring = rings.of(from);
        if ring.is_empty() || self.fixed[from as usize] {
            return None;
        }
        let near = self.near(rings, from);
        let open = near.iter().filter(|n| n.1 + n.2 == 1).count();
        if near.iter().any(|n| n.1 > 1 || n.2 > 1) || (open != 0 && open != 2) {
            return None;
        }
        let mut pairs = Vec::with_capacity(4);
        let mut found: Vec<(f64, u32, u32)> = Vec::with_capacity(near.len());
        for (to, out, back) in &near {
            // An open edge shrinks only along itself.
            if (open == 2 && out + back != 1) || !self.pairs(ring, from, *to, &mut pairs) {
                continue;
            }
            let (own, point) = (&self.planes[from as usize], self.at[*to as usize]);
            let moved = if own.weight > 0. { larger(own.at(point), 0.) / own.weight } else { 0. };
            let cost = self.apart(&pairs) + moved;
            if cost <= most {
                found.push((cost, *to, out + back));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let fits = |(_, to, shared): &&(f64, u32, u32)| {
            // Places next to both ends are those of the faces that go, or the surface would be pinched.
            let both = self.near(rings, *to).iter().filter(|n| near.iter().any(|m| m.0 == n.0)).count();
            both as u32 == *shared && ring.iter().all(|face| self.stays_up(*face, from, *to))
        };
        found.iter().find(fits).map(|(cost, to, _)| Step { cost: *cost, from, to: *to })
    }

    /// The squared length by which all vertices of a place are off after a step.
    fn apart(&self, pairs: &[(u32, u32)]) -> f64 {
        let (mut seen, mut moved) = (0., 0.);
        for (v, x) in pairs {
            let (miss, drift) = self.miss(*v, *x);
            seen += miss;
            moved = larger(moved, self.drift[*v as usize] + drift);
        }
        seen + moved * moved
    }

    /// Whether a face still looks to the same side after a step.
    fn stays_up(&self, face: u32, from: u32, to: u32) -> bool {
        let [_, a, b] = self.turned(face, from);
        if self.place[a as usize] == to || self.place[b as usize] == to {
            return true;
        }
        let (p, q, a, b) = (self.at[from as usize], self.at[to as usize], self.point(a), self.point(b));
        let (old, new) = (cross(sub(a, p), sub(b, p)), cross(sub(a, q), sub(b, q)));
        let lengths = dot(old, old).sqrt() * dot(new, new).sqrt();
        lengths > 0. && dot(old, new) > 0.25 * lengths
    }

    /// Shrink until every step costs more than `most`, a squared length.
    fn shrink(&mut self, most: f64) {
        let parts: Vec<u32> = (0..self.at.len().div_ceil(PART) as u32).collect();
        loop {
            let rings = Rings::new(&self.faces, &self.place, self.at.len());
            let part = |part: &u32| -> Vec<Step> {
                let first = *part as usize * PART;
                let places = first..(first + PART).min(self.at.len());
                places.filter_map(|place| self.step(&rings, place as u32, most)).collect()
            };
            let mut steps: Vec<Step> = jobs::map(&parts, part).into_iter().flatten().collect();
            steps.sort_by(|a, b| a.cost.total_cmp(&b.cost).then(a.from.cmp(&b.from)));
            // The dear ones wait: their neighbourhood may look better after the cheap ones.
            let Some(goal) = steps.get(steps.len() / 3).map(|step| step.cost * 1.5) else { break };
            let mut busy = vec![false; self.at.len()];
            let mut into: Vec<u32> = (0..self.place.len() as u32).collect();
            let mut moved: Vec<u32> = (0..self.at.len() as u32).collect();
            let (mut pairs, mut count) = (Vec::new(), 0);
            for step in steps.iter().take_while(|step| step.cost <= goal) {
                if busy[step.from as usize] || busy[step.to as usize] {
                    continue;
                }
                // What a step was judged by must not change before the next look.
                busy[step.from as usize] = true;
                self.near(&rings, step.from).iter().for_each(|near| busy[near.0 as usize] = true);
                self.pairs(rings.of(step.from), step.from, step.to, &mut pairs);
                self.worst = larger(self.worst, self.apart(&pairs));
                self.take(&pairs, &mut into);
                let planes = self.planes[step.from as usize];
                self.planes[step.to as usize].add(&planes);
                moved[step.from as usize] = step.to;
                count += 1;
            }
            for face in &mut self.faces {
                *face = face.map(|v| into[v as usize]);
            }
            let place = &self.place;
            self.faces.retain(|face| {
                let [a, b, c] = face.map(|v| place[v as usize]);
                a != b && b != c && c != a
            });
            self.home.iter_mut().filter(|home| **home != GONE).for_each(|home| *home = moved[*home as usize]);
            // The last few would need as long as all others.
            if count * 200 < self.faces.len() {
                break;
            }
        }
    }

    /// Give what vertices know to those that take their place.
    fn take(&mut self, pairs: &[(u32, u32)], into: &mut [u32]) {
        for (v, x) in pairs {
            let drift = self.drift[*v as usize] + self.miss(*v, *x).1;
            self.drift[*x as usize] = larger(self.drift[*x as usize], drift);
            let (v, x) = (*v as usize, *x as usize);
            let base = self.base[v];
            self.base[x].iter_mut().zip(&base).for_each(|(own, more)| own.add(more));
            for k in 0..self.each {
                let slope = self.slopes[v * self.each + k];
                (0..4).for_each(|i| self.slopes[x * self.each + k][i] += slope[i]);
            }
            into[v] = x as u32;
        }
    }

    /// Leave out loose pieces that are not longer than `size`, up to the area `spare`.
    fn sweep(&mut self, size: f64, spare: &mut f64) {
        let mut root: Vec<u32> = (0..self.at.len() as u32).collect();
        fn find(root: &mut [u32], mut i: u32) -> u32 {
            while root[i as usize] != i {
                root[i as usize] = root[root[i as usize] as usize];
                i = root[i as usize];
            }
            i
        }
        for face in &self.faces {
            let [a, b, c] = face.map(|v| find(&mut root, self.place[v as usize]));
            let least = a.min(b).min(c);
            [a, b, c].iter().for_each(|i| root[*i as usize] = least);
        }
        let roots: Vec<u32> = (0..root.len() as u32).map(|i| find(&mut root, i)).collect();
        let of = |face: &[u32; 3]| roots[self.place[face[0] as usize] as usize];
        // The box and the area of each piece.
        let mut pieces = vec![([f64::MAX; 3], [f64::MIN; 3], 0.); self.at.len()];
        for face in &self.faces {
            let normal = self.normal(*face);
            let piece = &mut pieces[of(face) as usize];
            for point in face.map(|v| self.point(v)) {
                for i in 0..3 {
                    piece.0[i] = -larger(-piece.0[i], -point[i]);
                    piece.1[i] = larger(piece.1[i], point[i]);
                }
            }
            piece.2 += dot(normal, normal).sqrt() * 0.5;
        }
        let mut gone = vec![false; self.at.len()];
        for (i, (low, high, area)) in pieces.iter().enumerate().filter(|(_, piece)| piece.2 > 0.) {
            let across = sub(*high, *low);
            if dot(across, across) <= size * size && *area <= *spare {
                *spare -= area;
                self.worst = larger(self.worst, dot(across, across));
                gone[i] = true;
            }
        }
        let faces = self.faces.iter().filter(|face| !gone[of(face) as usize]).copied().collect();
        self.faces = faces;
        for home in self.home.iter_mut().filter(|home| **home != GONE) {
            if gone[roots[*home as usize] as usize] {
                *home = GONE;
            }
        }
    }

    /// The largest distance between this and the `whole` surface, both ways, as it is and with bent joints.
    fn distance(&mut self, whole: &[[u32; 3]]) -> f64 {
        let far = self.distance_here(whole);
        if self.bent.is_empty() {
            return far;
        }
        std::mem::swap(&mut self.at, &mut self.bent);
        let more = self.distance_here(whole);
        std::mem::swap(&mut self.at, &mut self.bent);
        // So bent it is about as far off as an elbow at 55 degrees, as the corners between two bones shrink together.
        larger(far, more)
    }

    fn distance_here(&self, whole: &[[u32; 3]]) -> f64 {
        let own = Rings::new(&self.faces, &self.place, self.at.len());
        let first = Rings::new(whole, &self.place, self.at.len());
        let places: Vec<u32> = (0..self.at.len() as u32).collect();
        let there = |part: &&[u32]| {
            let used = part.iter().filter(|p| !first.of(**p).is_empty() && self.home[**p as usize] != GONE);
            let far = used.map(|p| self.walk(self.at[*p as usize], &[self.home[*p as usize]], &self.faces, &own));
            far.fold(0., larger)
        };
        let back = |part: &&[[u32; 3]]| {
            let far = part.iter().map(|face| {
                let [a, b, c] = face.map(|v| self.point(v));
                let mid = |a: P, b: P| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, (a[2] + b[2]) * 0.5];
                let points = [mid(a, b), mid(b, c), mid(c, a), mid(mid(a, b), c)];
                let start = face.map(|v| self.place[v as usize]);
                points.map(|point| self.walk(point, &start, whole, &first)).into_iter().fold(0., larger)
            });
            far.fold(0., larger)
        };
        let there = jobs::map(&places.chunks(PART).collect::<Vec<_>>(), there).into_iter().fold(0., larger);
        let back = jobs::map(&self.faces.chunks(PART).collect::<Vec<_>>(), back).into_iter().fold(0., larger);
        larger(there, back).sqrt()
    }

    /// The squared distance from a point to a surface, or a bit more: walk from face to face while it gets nearer.
    fn walk(&self, point: P, start: &[u32], faces: &[[u32; 3]], rings: &Rings) -> f64 {
        let direct = sub(point, self.at[start[0] as usize]);
        let (mut best, mut at) = (dot(direct, direct), None);
        let look = |places: &[u32], best: &mut f64, at: &mut Option<u32>| {
            let mut nearer = false;
            for face in places.iter().flat_map(|place| rings.of(*place)) {
                let far = to_face(point, faces[*face as usize].map(|v| self.point(v)));
                if far < *best {
                    (*best, *at, nearer) = (far, Some(*face), true);
                }
            }
            nearer
        };
        let mut nearer = look(start, &mut best, &mut at);
        while nearer {
            let Some(face) = at else { break };
            nearer = look(&faces[face as usize].map(|v| self.place[v as usize]), &mut best, &mut at);
        }
        best
    }
}

/// The squared distance from a point to a triangle, by the region that the point lies in.
fn to_face(p: P, [a, b, c]: [P; 3]) -> f64 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let square = |d: P| dot(d, d);
    let along = |from: P, edge: P, by: f64| square(sub(sub(p, from), times(edge, by)));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0. && d2 <= 0. {
        return square(ap);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0. && d4 <= d3 {
        return square(bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return if d1 > d3 { along(a, ab, d1 / (d1 - d3)) } else { square(ap) };
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0. && d5 <= d6 {
        return square(cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return if d2 > d6 { along(a, ac, d2 / (d2 - d6)) } else { square(ap) };
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        let whole = (d4 - d3) + (d5 - d6);
        return if whole > 0. { along(b, sub(c, b), (d4 - d3) / whole) } else { square(bp) };
    }
    let whole = va + vb + vc;
    if whole > 0. { square(sub(sub(ap, times(ab, vb / whole)), times(ac, vc / whole))) } else { larger(0., square(ap)) }
}

/// How many surfaces have an own border at a point.
type Shared = HashMap<[u32; 3], u32>;

fn key(point: [f32; 3]) -> [u32; 3] {
    // The two zeros are one place.
    point.map(|n| if n == 0. { 0 } else { n.to_bits() })
}

/// The faces with their vertices joined where everything is equal, the file's vertex of each, and its place.
struct Welded {
    faces: Vec<[u32; 3]>,
    source: Vec<u32>,
    place: Vec<u32>,
    points: Vec<[f32; 3]>,
}

fn weld(model: &Model, mesh: u32, index: usize, surface: &Surface) -> Welded {
    let corners = model.corners(surface.first_index, surface.indices);
    let points: Vec<[f32; 3]> = model.points(surface).iter().map(|p| [p.x, p.y, p.z]).collect();
    let offsets = offsets(model, mesh, index);
    let mut rows: Vec<u8> = Vec::new();
    let streams = [model.normals(), model.tangents(), model.attributes(), model.influence_data()];
    let each = streams.map(|stream| stream.len() / model.vertices.max(1) as usize);
    for (i, point) in points.iter().enumerate() {
        rows.extend(key(*point).iter().flat_map(|n| n.to_le_bytes()));
        for (stream, each) in streams.iter().zip(each) {
            rows.extend(&stream[(surface.first_vertex as usize + i) * each..][..each]);
        }
        for target in &offsets {
            rows.extend(target[i].iter().flat_map(|n| n.to_le_bytes()));
        }
    }
    let row = rows.len() / points.len().max(1);
    let (mut vertices, mut places) = (HashMap::new(), HashMap::new());
    let mut welded = Welded { faces: Vec::new(), source: Vec::new(), place: Vec::new(), points: Vec::new() };
    let mut number = |corner: u32| {
        let i = corner as usize;
        *vertices.entry(&rows[i * row..][..row]).or_insert_with(|| {
            let place = *places.entry(key(points[i])).or_insert_with(|| {
                welded.points.push(points[i]);
                welded.points.len() as u32 - 1
            });
            welded.source.push(corner);
            welded.place.push(place);
            welded.source.len() as u32 - 1
        })
    };
    let faces: Vec<[u32; 3]> = corners.as_chunks::<3>().0.iter().map(|face| face.map(&mut number)).collect();
    let place = |v: u32| welded.place[v as usize];
    let flat = |face: &&[u32; 3]| place(face[0]) != place(face[1]) && place(face[1]) != place(face[2]);
    welded.faces = faces.iter().filter(flat).filter(|face| place(face[2]) != place(face[0])).copied().collect();
    welded
}

/// Where morph targets move each vertex of a surface.
fn offsets(model: &Model, mesh: u32, index: usize) -> Vec<Vec<[f32; 3]>> {
    let Some(morph) = model.morph(mesh) else { return Vec::new() };
    let one = |target| model.morph_offsets(morph, index, target).iter().map(|(p, _)| [p.x, p.y, p.z]).collect();
    (0..morph.names.len()).map(one).filter(|list: &Vec<_>| !list.is_empty()).collect()
}

/// The places on an open edge.
fn borders(welded: &Welded) -> Vec<bool> {
    let mut edges: HashMap<[u32; 2], u32> = HashMap::new();
    for face in &welded.faces {
        let [a, b, c] = face.map(|v| welded.place[v as usize]);
        for [a, b] in [[a, b], [b, c], [c, a]] {
            *edges.entry([a.min(b), a.max(b)]).or_default() += 1;
        }
    }
    let mut open = vec![false; welded.points.len()];
    edges.iter().filter(|(_, count)| **count == 1).flat_map(|(edge, _)| edge).for_each(|p| open[*p as usize] = true);
    open
}

/// Where the vertices of a surface with bones go when each joint turns by a third around the diagonal of its axes. That
/// is a hard bend for any of them, and needs no sines: the axes only change places. In the units of the mesh.
fn bent(model: &Model, mesh: u32, surface: &Surface) -> Option<Vec<P>> {
    let shows = |node: &u32| model.nodes.get(*node as usize).is_some_and(|node| node.mesh == Some(mesh));
    let skin = model.skins.iter().find(|skin| skin.nodes.iter().any(shows))?;
    let influences = model.influences(surface);
    let axes = [Vec3::new(0., 0., 1.), Vec3::new(1., 0., 0.), Vec3::new(0., 1., 0.)];
    let turn = Transform3D::new(Basis { rows: axes }, Vec3::ZERO);
    let (mut rest, mut turned) = (Vec::<Transform3D>::new(), Vec::<Transform3D>::new());
    for (i, node) in model.nodes.iter().enumerate() {
        let after = |list: &[Transform3D]| match node.parent.and_then(|parent| list.get(parent as usize)) {
            Some(parent) => *parent * node.transform,
            None => node.transform,
        };
        let (still, moved) = (after(&rest), after(&turned));
        rest.push(still);
        turned.push(if skin.joints.contains(&(i as u32)) { moved * turn } else { moved });
    }
    let binds = || skin.joints.iter().zip(&skin.inverse_binds);
    let matrices: Vec<Transform3D> = binds().map(|(node, bind)| turned[*node as usize] * *bind).collect();
    let (node, bind) = binds().next()?;
    let rows = (rest[*node as usize] * *bind).basis.rows.map(|row| [row.x, row.y, row.z].map(f64::from));
    let scale = (rows.iter().map(|row| dot(*row, *row)).fold(0., |a, b| a + b) / 3.).sqrt();
    let place = |(point, (joints, weights)): (&Vec3, &([u16; 4], [f32; 4]))| {
        let mut sum = [0.; 3];
        for (joint, weight) in joints.iter().zip(weights) {
            let at = matrices.get(*joint as usize).map_or(*point, |matrix| *matrix * *point);
            (0..3).for_each(|i| sum[i] += f64::from([at.x, at.y, at.z][i]) * f64::from(*weight));
        }
        times(sum, 1. / scale)
    };
    let points: Vec<P> = model.points(surface).iter().zip(&influences).map(place).collect();
    let fine = !points.is_empty() && points.iter().flatten().all(|n| n.is_finite());
    fine.then_some(points)
}

fn has_pictures(model: &Model, surface: &Surface) -> bool {
    let Some(index) = surface.material.map(|index| index as usize) else { return false };
    let material = &model.materials[index];
    let more = model.finishes.get(index).is_some_and(|finish| {
        finish.metallic_roughness_image.is_some() || finish.occlusion_image.is_some() || finish.emission_image.is_some()
    });
    more || material.image.is_some() || material.normal_map.is_some() || material.shader.is_some()
}

/// Everything about a surface that decides its levels, and its size in the units of the mesh.
fn shape(model: &Model, mesh: u32, index: usize, surface: &Surface, welded: &Welded, fixed: Vec<bool>) -> (Shape, f64) {
    let middle = surface.bounds.position + surface.bounds.size * 0.5;
    let sides = [surface.bounds.size.x, surface.bounds.size.y, surface.bounds.size.z].map(f64::from);
    let size = sides.into_iter().fold(0., larger);
    let middle = [middle.x, middle.y, middle.z].map(f64::from);
    let place = |p: &[f32; 3]| times(sub(p.map(f64::from), middle), 1. / size);
    let vertices = || welded.source.iter().map(|v| *v as usize);
    let sane = |n: f32| if n.is_finite() { f64::from(n) } else { 0. };

    let (uvs, uvs2, colors, normals) =
        (model.uvs(surface), model.uvs2(surface), model.colors(surface), model.directions(surface));
    let mut slides: Vec<Vec<f64>> = Vec::new();
    for list in [&uvs, &uvs2].into_iter().filter(|list| list.iter().any(|uv| *uv != list[0])) {
        slides.push(vertices().map(|v| sane(list[v].x)).collect());
        slides.push(vertices().map(|v| sane(list[v].y)).collect());
    }
    let at: Vec<P> = welded.points.iter().map(place).collect();
    // A picture slides by a length: as much as it takes on the surface.
    let twice = |[a, b, c]: [P; 3]| {
        let normal = cross(sub(b, a), sub(c, a));
        dot(normal, normal).sqrt()
    };
    let space = welded.faces.iter().map(|f| twice(f.map(|v| at[welded.place[v as usize] as usize])));
    let space = space.fold(0., |a, b| a + b);
    let counts = if has_pictures(model, surface) { 1. } else { UNUSED };
    for pair in slides.chunks_mut(2) {
        let flat = |v: u32| [pair[0][v as usize], pair[1][v as usize], 0.];
        let picture = welded.faces.iter().map(|f| twice(f.map(flat))).fold(0., |a, b| a + b);
        let scale = if picture > 1e-9 { (space / picture).sqrt() } else { 1. };
        pair.iter_mut().flatten().for_each(|n| *n *= scale * counts);
    }
    // Numbers near zero keep more of their digits.
    let posed = bent(model, mesh, surface).map(|points| {
        let first = points[0];
        points.into_iter().map(|p| times(sub(p, first), 1. / size)).collect::<Vec<P>>()
    });
    let mut bent = vec![[0.; 3]; if posed.is_some() { at.len() } else { 0 }];
    let mut lists = slides;
    if let Some(posed) = &posed {
        lists.extend((0..3).map(|k| vertices().map(|v| posed[v][k] * POSE).collect::<Vec<_>>()));
        vertices().zip(&welded.place).for_each(|(v, place)| bent[*place as usize] = posed[v]);
    }
    let count = lists.len();
    for part in [|n: Vec3| n.x, |n: Vec3| n.y, |n: Vec3| n.z] {
        lists.push(vertices().map(|v| sane(part(normals[v])) * NORMAL).collect());
    }
    if colors.iter().any(|color| *color != colors[0]) {
        lists.extend((0..4).map(|k| vertices().map(|v| f64::from(colors[v][k]) / 255. * COLOR).collect::<Vec<_>>()));
    }
    let targets = offsets(model, mesh, index);
    let morph = |v: usize| targets.iter().map(move |target| times(target[v].map(sane), 1. / size));
    let shape = Shape {
        values: (0..welded.source.len()).flat_map(|v| lists.iter().map(move |list| list[v])).collect(),
        each: lists.len(),
        slides: count,
        bent,
        morphs: vertices().flat_map(morph).collect(),
        targets: targets.len(),
        drift: vec![0.; welded.source.len()],
        home: (0..at.len() as u32).collect(),
        worst: 0.,
        planes: Vec::new(),
        base: Vec::new(),
        slopes: Vec::new(),
        fixed,
        at,
        place: welded.place.clone(),
        source: welded.source.clone(),
        faces: welded.faces.clone(),
    };
    (shape, size)
}

/// The levels of one surface: how far each is off, in the units of the mesh, and its corners.
fn levels(shape: &mut Shape, size: f64) -> Vec<(f32, Vec<u32>)> {
    let whole = shape.faces.clone();
    shape.weigh();
    let area = shape.area();
    let mut spare = area * CRUMBS;
    let mut found: Vec<(f32, Vec<u32>)> = Vec::new();
    let mut before = whole.len();
    for step in STEPS {
        shape.shrink(step * step);
        shape.sweep(step, &mut spare);
        let count = shape.faces.len();
        if count == 0 || shape.area() < THIN * area {
            break;
        }
        if count as f64 > GAIN * before as f64 {
            continue;
        }
        let far = larger(shape.distance(&whole), shape.worst.sqrt());
        // Not less than the one before, and never nothing: near it is the file that counts.
        let far = larger(far, step * 0.1) * size;
        let edge = larger(far, found.last().map_or(0., |level| f64::from(level.0) * 1.01)) as f32;
        let corners = shape.faces.iter().flatten().map(|v| shape.source[*v as usize]).collect();
        found.push((edge, corners));
        before = count;
    }
    found
}

/// Why a large surface has no levels.
fn reason(welded: &Welded, open: &[bool]) -> &'static str {
    let mut corners = vec![0; welded.points.len()];
    welded.place.iter().for_each(|place| corners[*place as usize] += 1);
    let split = corners.iter().filter(|count| **count > 2).count();
    if split * 2 > corners.len() {
        "most of its faces have corners of their own, as without smooth normals"
    } else if open.iter().filter(|open| **open).count() * 2 > open.len() {
        "it is made of loose pieces, as leaves are"
    } else {
        "with fewer triangles it would look different"
    }
}

/// Give the surfaces of a heavy model up to three coarser levels. With `asked` it does so for any model, or for none.
/// A file that brings levels keeps them and gets no others.
pub(crate) fn make(model: &mut Model, asked: Option<bool>) {
    let surfaces = || model.meshes.iter().flat_map(|mesh| &mesh.surfaces);
    let heavy = surfaces().map(|surface| surface.indices / 3).fold(0, u32::saturating_add) >= LIMIT;
    if !asked.unwrap_or(heavy) || surfaces().any(|surface| !surface.lods.is_empty()) {
        return;
    }
    let worth = WORTH[usize::from(asked == Some(true))];
    let mut list: Vec<(u32, usize)> = Vec::new();
    for (m, mesh) in model.meshes.iter().enumerate() {
        let worthy = mesh.surfaces.iter().enumerate().filter(|(_, surface)| surface.indices / 3 >= worth);
        list.extend(worthy.map(|(i, _)| (m as u32, i)));
    }
    let of = |(mesh, index): (u32, usize)| &model.meshes[mesh as usize].surfaces[index];
    let welded = jobs::map(&list, |key| {
        let welded = weld(model, key.0, key.1, of(*key));
        let open = borders(&welded);
        (welded, open)
    });
    // Where two surfaces meet, both keep the edge, since each picks its level alone.
    let mut shared = Shared::new();
    for (welded, open) in &welded {
        let edge = welded.points.iter().zip(open).filter(|(_, open)| **open);
        edge.for_each(|(point, _)| *shared.entry(key(*point)).or_default() += 1);
    }
    for surface in surfaces().filter(|surface| surface.indices / 3 < worth) {
        let points = model.points(surface);
        points.iter().for_each(|p| *shared.entry(key([p.x, p.y, p.z])).or_default() += 1);
    }
    let work: Vec<_> = list.iter().zip(&welded).collect();
    let made = jobs::map(&work, |(id, (welded, open))| {
        let meets = |p: &[f32; 3]| shared.get(&key(*p)).is_some_and(|count| *count > 1);
        let fixed = welded.points.iter().zip(open).map(|(p, open)| *open && meets(p)).collect();
        let (mut shape, size) = shape(model, id.0, id.1, of(**id), welded, fixed);
        levels(&mut shape, size)
    });
    let start = model.indices;
    let mut corners: Vec<u32> = Vec::new();
    for (((mesh, index), made), (welded, open)) in list.into_iter().zip(made).zip(&welded) {
        let mesh = &mut model.meshes[mesh as usize];
        let surface = &mut mesh.surfaces[index];
        if made.is_empty() && surface.indices / 3 >= NOTED {
            let (count, name) = (surface.indices / 3, &mesh.name);
            model.notes.push(format!("{count} triangles of {name} have no coarser levels: {}", reason(welded, open)));
        }
        for (edge, level) in made {
            surface.lods.push(Lod { edge, first_index: start + corners.len() as u32, indices: level.len() as u32 });
            corners.extend(level);
        }
    }
    model.add_corners(&corners);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gltf;
    use serde_json::json;

    /// A mesh for a file. Its numbers come from square roots at most, so they are the same on every computer.
    #[derive(Clone, Default)]
    struct Part {
        at: Vec<[f32; 3]>,
        normals: Vec<[f32; 3]>,
        uvs: Vec<[f32; 2]>,
        /// How much of each vertex follows the second of two bones.
        follows: Vec<f32>,
        /// Where a morph target moves each vertex.
        moves: Vec<[f32; 3]>,
        faces: Vec<[u32; 3]>,
    }

    fn file(parts: &[Part]) -> Model {
        let (mut data, mut views, mut lists) = (Vec::<u8>::new(), Vec::new(), Vec::new());
        let mut list = |numbers: Vec<u8>, each: usize, component: u32, kind: &str| {
            views.push(json!({"buffer": 0, "byteOffset": data.len(), "byteLength": numbers.len()}));
            lists.push(json!({"bufferView": views.len() - 1, "componentType": component,
                "count": numbers.len() / each, "type": kind}));
            data.extend(numbers);
            lists.len() - 1
        };
        let bytes = |floats: &[f32]| floats.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
        let mut primitives = Vec::new();
        for part in parts {
            let mut of = json!({"POSITION": list(bytes(part.at.as_flattened()), 12, 5126, "VEC3")});
            if !part.normals.is_empty() {
                of["NORMAL"] = json!(list(bytes(part.normals.as_flattened()), 12, 5126, "VEC3"));
            }
            if !part.uvs.is_empty() {
                of["TEXCOORD_0"] = json!(list(bytes(part.uvs.as_flattened()), 8, 5126, "VEC2"));
            }
            if !part.follows.is_empty() {
                let weights: Vec<f32> = part.follows.iter().flat_map(|w| [1. - w, *w, 0., 0.]).collect();
                of["WEIGHTS_0"] = json!(list(bytes(&weights), 16, 5126, "VEC4"));
                of["JOINTS_0"] = json!(list([0, 1, 0, 0].repeat(part.follows.len()), 4, 5121, "VEC4"));
            }
            let corners = part.faces.as_flattened().iter().flat_map(|n| n.to_le_bytes()).collect();
            let mut primitive = json!({"attributes": of, "indices": list(corners, 4, 5125, "SCALAR")});
            if !part.moves.is_empty() {
                let moves = list(bytes(part.moves.as_flattened()), 12, 5126, "VEC3");
                primitive["targets"] = json!([{"POSITION": moves}]);
            }
            primitives.push(primitive);
        }
        let mut text = json!({"meshes": [{"name": "Body", "primitives": primitives}],
            "nodes": [{"name": "body", "mesh": 0}, {"name": "root", "children": [2]}, {"name": "tip"}], "accessors": lists,
            "bufferViews": views, "buffers": [{"uri": "a.bin", "byteLength": data.len()}]});
        if parts.iter().any(|part| !part.follows.is_empty()) {
            text["skins"] = json!([{"joints": [1, 2]}]);
            text["nodes"][0]["skin"] = json!(0);
        }
        gltf::read("a.gltf", text.to_string().as_bytes(), &|_| Some(data.clone())).unwrap().0
    }

    /// A wave between -1 and 1 that repeats after 4.
    fn wave(x: f32) -> f32 {
        let x = (x * 0.25 + 100.).fract() * 4.;
        let half = |x: f32| x * (2. - x);
        if x < 2. { half(x) } else { -half(x - 2.) }
    }

    /// A body with bumps, from six squares of `n` times `n` fields that each have the whole picture.
    fn ball(n: u32) -> Part {
        let mut part = Part::default();
        for side in 0..6 {
            let first = part.at.len() as u32;
            for i in 0..(n + 1) * (n + 1) {
                let field = [i % (n + 1), i / (n + 1)].map(|k| k as f32);
                let uv = field.map(|k| k / n as f32);
                // Counted from the middle, so that neighbours give their common points the same numbers.
                let [u, v] = field.map(|k| (k * 2. - n as f32) / n as f32);
                let w = if side < 3 { 1. } else { -1. };
                // The turn keeps the faces outside on both ends.
                let turned = [u * w, v, w];
                let axis = [side % 3, (side + 1) % 3, (side + 2) % 3];
                let mut p = [0.; 3];
                (0..3).for_each(|k| p[axis[k]] = turned[k]);
                let length = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                let normal = p.map(|x| x / length);
                let bump = 1. + 0.03 * wave(normal[0] * 6.) * wave(normal[1] * 5.) * wave(normal[2] * 4. + 1.);
                part.at.push(normal.map(|x| x * bump));
                part.normals.push(normal);
                part.uvs.push(uv);
            }
            part.faces.extend(fields(n, n).map(|face| face.map(|v| v + first)));
        }
        part
    }

    fn fields(wide: u32, deep: u32) -> impl Iterator<Item = [u32; 3]> {
        (0..wide * deep).flat_map(move |i| {
            let a = i / wide * (wide + 1) + i % wide;
            [[a, a + 1, a + wide + 2], [a, a + wide + 2, a + wide + 1]]
        })
    }

    /// Hills over a square of 2 metres that begins at `x`.
    fn hills(n: u32, x: f32) -> Part {
        let mut part = Part { faces: fields(n, n).collect(), ..Part::default() };
        for i in 0..(n + 1) * (n + 1) {
            let (u, v) = ((i % (n + 1)) as f32 / n as f32, (i / (n + 1)) as f32 / n as f32);
            let at = [x + u * 2., v * 2.];
            part.at.push([at[0], at[1], 0.1 * wave(at[0] * 3.) * wave(at[1] * 2.)]);
            part.normals.push([0., 0., 1.]);
            part.uvs.push([u, v]);
        }
        part
    }

    /// The ball drawn out along x, with two bones and a morph target.
    fn arm(n: u32) -> Part {
        let mut part = ball(n);
        part.at.iter_mut().for_each(|p| p[0] *= 4.);
        part.follows = part.at.iter().map(|p| (p[0] * 0.5 + 0.5).clamp(0., 1.)).collect();
        part.moves = part.at.iter().map(|p| [0., (p[0] - 2.).max(0.) * 0.5, 0.]).collect();
        part
    }

    /// A plate of two metres with boxes of four millimetres on it.
    fn rivets() -> Part {
        let mut part = hills(40, 0.);
        part.at.iter_mut().for_each(|p| p[2] = 0.);
        for i in 0..60u32 {
            let corner = [0.11 + 0.2 * (i % 10) as f32, 0.21 + 0.3 * (i / 10) as f32, 0.];
            for side in 0..6 {
                let axis = [side % 3, (side + 1) % 3, (side + 2) % 3];
                let (first, up) = (part.at.len() as u32, side < 3);
                for (u, v) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
                    let mut p = corner;
                    let own = if up { [1., u, v] } else { [0., v, u] };
                    (0..3).for_each(|k| p[axis[k]] += own[k] * 0.004);
                    let mut normal = [0.; 3];
                    normal[axis[0]] = if up { 1. } else { -1. };
                    part.at.push(p);
                    part.normals.push(normal);
                    part.uvs.push([0., 0.]);
                }
                part.faces.extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
            }
        }
        part
    }

    /// A straight tube of four metres along x that bends in its middle, as a limb of a figure that spreads its arms.
    fn limb() -> Part {
        let (rings, around) = (80, 24);
        let mut part = Part { faces: fields(around, rings).collect(), ..Part::default() };
        for i in 0..(rings + 1) * (around + 1) {
            let x = 4. * (i / (around + 1)) as f32 / rings as f32 - 2.;
            let turn = (i % (around + 1) % around) as f32 / around as f32 * std::f32::consts::TAU;
            part.at.push([x, turn.cos() * 0.3, turn.sin() * 0.3]);
            part.normals.push([0., turn.cos(), turn.sin()]);
            part.follows.push((x * 2. + 0.5).clamp(0., 1.));
        }
        part
    }

    fn surfaces(model: &Model) -> &[Surface] {
        &model.meshes[0].surfaces
    }

    fn faces(model: &Model, first: u32, count: u32) -> Vec<[u32; 3]> {
        model.corners(first, count).as_chunks::<3>().0.to_vec()
    }

    /// The largest distance between two surfaces over the same points, seen from corners and middles.
    fn gap(at: &[P], one: &[[u32; 3]], two: &[[u32; 3]]) -> f64 {
        let of = |face: &[u32; 3]| face.map(|v| at[v as usize]);
        let far = |from: &[[u32; 3]], to: &[[u32; 3]]| {
            let points = from.iter().map(of).flat_map(|[a, b, c]| {
                let sum: P = std::array::from_fn(|i| a[i] + b[i] + c[i]);
                [a, b, c, times(sum, 1. / 3.)]
            });
            points.map(|p| to.iter().map(|face| to_face(p, of(face))).fold(f64::MAX, f64::min)).fold(0., f64::max)
        };
        far(one, two).max(far(two, one)).sqrt()
    }

    #[test]
    fn a_point_is_as_far_from_a_face_as_from_its_nearest_point() {
        let corners = [[0., 0., 0.], [3., 0., 1.], [1., 2., 0.]];
        for i in 0..343 {
            let p = [i % 7, i / 7 % 7, i / 49].map(|n| f64::from(n) - 2.5);
            let spots = (0..=60).flat_map(|a| (0..=60 - a).map(move |b| (f64::from(a) / 60., f64::from(b) / 60.)));
            let far = spots.map(|(a, b)| {
                let q: P = std::array::from_fn(|k| corners[1][k] * a + corners[2][k] * b);
                dot(sub(p, q), sub(p, q)).sqrt()
            });
            let (far, exact) = (far.fold(f64::MAX, f64::min), to_face(p, corners).sqrt());
            assert!(exact <= far + 1e-9 && far < exact + 0.03, "{p:?}: {exact} and not {far}");
        }
    }

    #[test]
    fn a_level_is_as_near_as_it_says_and_has_no_cracks() {
        let mut model = file(&[ball(14)]);
        make(&mut model, Some(true));
        let surface = &surfaces(&model)[0];
        assert!(surface.lods.len() >= 2, "{:?}", surface.lods);
        let points = model.points(surface);
        let at: Vec<P> = points.iter().map(|p| [p.x, p.y, p.z].map(f64::from)).collect();
        let whole = faces(&model, surface.first_index, surface.indices);
        let (mut edge, mut count) = (0., surface.indices);
        for lod in &surface.lods {
            assert!(lod.edge > edge && f64::from(lod.indices) <= f64::from(count) * GAIN, "{:?}", surface.lods);
            (edge, count) = (lod.edge, lod.indices);
            let level = faces(&model, lod.first_index, lod.indices);
            let far = gap(&at, &whole, &level);
            assert!(far <= f64::from(edge) * 1.0001, "{far} and not {edge}");
            // The seams of the picture are closed: each edge has a face on both sides.
            let mut edges = HashMap::new();
            for [a, b, c] in level.iter().map(|face| face.map(|v| key(points[v as usize].into()))) {
                for [a, b] in [[a, b], [b, c], [c, a]] {
                    *edges.entry([a.min(b), a.max(b)]).or_insert(0) += 1;
                }
            }
            assert!(edges.values().all(|faces| *faces == 2));
        }
    }

    #[test]
    fn loose_pieces_go_when_nobody_can_see_them() {
        let mut model = file(&[rivets()]);
        make(&mut model, Some(true));
        let surface = &surfaces(&model)[0];
        let at: Vec<P> = model.points(surface).iter().map(|p| [p.x, p.y, p.z].map(f64::from)).collect();
        let whole = faces(&model, surface.first_index, surface.indices);
        let mut left = Vec::new();
        for lod in &surface.lods {
            let level = faces(&model, lod.first_index, lod.indices);
            left.push(level.iter().filter(|face| face.iter().any(|v| at[*v as usize][2] > 0.)).count());
            let far = gap(&at, &whole, &level);
            assert!(far <= f64::from(lod.edge) * 1.0001, "{far} and not {}", lod.edge);
        }
        assert!(left.first() > Some(&0) && left.last() == Some(&0), "{left:?}");
    }

    #[test]
    fn a_straight_limb_keeps_the_rings_that_bend() {
        let mut model = file(&[limb()]);
        make(&mut model, Some(true));
        let lods = &surfaces(&model)[0].lods;
        // It is made for an error of 4 millimetres.
        assert!(lods[0].edge < 0.012, "{lods:?}");
    }

    #[test]
    fn surfaces_keep_the_edge_where_they_meet() {
        let mut model = file(&[hills(24, -2.), hills(24, 0.)]);
        make(&mut model, Some(true));
        let seam = |surface: &Surface, first: u32, count: u32| {
            let points = model.points(surface);
            let used: std::collections::BTreeSet<u32> = model.corners(first, count).into_iter().collect();
            let mut seam: Vec<_> = used.iter().map(|v| points[*v as usize]).filter(|p| p.x == 0.).collect();
            seam.sort_by(|a, b| a.y.total_cmp(&b.y));
            seam
        };
        for surface in surfaces(&model) {
            assert!(!surface.lods.is_empty());
            let whole = seam(surface, surface.first_index, surface.indices);
            assert_eq!(whole.len(), 25);
            for lod in &surface.lods {
                assert_eq!(seam(surface, lod.first_index, lod.indices), whole);
            }
        }
    }

    #[test]
    fn what_bends_and_changes_still_does() {
        let mut model = file(&[arm(16)]);
        make(&mut model, Some(true));
        let surface = &surfaces(&model)[0];
        assert!(!surface.lods.is_empty());
        let (points, bends) = (model.points(surface), model.influences(surface));
        let moves = model.morph_offsets(model.morph(0).unwrap(), 0, 0);
        let whole = faces(&model, surface.first_index, surface.indices);
        // An elbow with a right angle, and the target at its full strength.
        let bent = |i: usize| {
            let (joints, weights) = bends[i];
            let second: f32 = (0..4).filter(|k| joints[*k] == 1).map(|k| weights[k]).sum();
            let p = points[i];
            [p.x * (1. - second), p.y + p.x * second, p.z].map(f64::from)
        };
        let moved = |i: usize| [points[i].x, points[i].y + moves[i].0.y, points[i].z].map(f64::from);
        for at in [(0..points.len()).map(bent).collect::<Vec<P>>(), (0..points.len()).map(moved).collect()] {
            for lod in &surface.lods {
                let far = gap(&at, &whole, &faces(&model, lod.first_index, lod.indices));
                // A right angle is more than what is measured.
                assert!(far <= f64::from(lod.edge) * 2., "{far} and not {}", lod.edge);
            }
        }
    }

    #[test]
    fn only_heavy_files_and_those_asked_for_change() {
        let (light, heavy) = (file(&[ball(28)]), file(&[ball(29)]));
        let after = |model: &Model, asked| {
            let mut model = model.clone();
            make(&mut model, asked);
            model
        };
        assert_eq!((surfaces(&light)[0].indices / 3, surfaces(&heavy)[0].indices / 3), (9408, 10092));
        assert_eq!(after(&light, None), light);
        assert_eq!(after(&heavy, Some(false)), heavy);
        let made = after(&heavy, None);
        assert!(!surfaces(&made)[0].lods.is_empty() && !surfaces(&after(&light, Some(true)))[0].lods.is_empty());
        // The vertices and the first corners stay, and a file with levels keeps them.
        assert_eq!((made.positions(), made.attributes()), (heavy.positions(), heavy.attributes()));
        assert!(made.index_data().starts_with(heavy.index_data()));
        assert_eq!(after(&made, Some(true)), made);
    }

    #[test]
    fn a_surface_that_cannot_shrink_is_told() {
        let mut flat = ball(20);
        flat.normals.clear();
        let mut leaves = Part::default();
        for i in 0..2500u32 {
            let at = [i % 50, i / 50 % 10, i / 500].map(|n| n as f32 + wave(i as f32 * 0.37) * 0.3);
            let first = i * 3;
            leaves.at.extend([at, [at[0] + 0.3, at[1], at[2]], [at[0], at[1] + 0.3, at[2]]]);
            leaves.normals.extend([[0., 0., 1.]; 3]);
            leaves.faces.push([first, first + 1, first + 2]);
        }
        for (part, words) in [(flat, "as without smooth normals"), (leaves, "loose pieces, as leaves are")] {
            let mut model = file(&[part]);
            make(&mut model, Some(true));
            assert!(surfaces(&model)[0].lods.is_empty());
            assert!(model.notes.iter().any(|note| note.contains(words)), "{:?}", model.notes);
        }
    }

    /// Another number here means that games on two kinds of computers may no longer get the same files. It is right
    /// only after a wanted change of the levels, and then for all computers.
    #[test]
    fn every_computer_makes_the_same_bytes() {
        let hash = |parts: &[Part]| {
            let mut model = file(parts);
            make(&mut model, Some(true));
            let lods: Vec<_> =
                surfaces(&model).iter().flat_map(|s| &s.lods).map(|l| (l.edge.to_bits(), l.indices)).collect();
            assert!(!lods.is_empty());
            blake3::hash(&[format!("{lods:?}").as_bytes(), &model.data].concat()).to_hex()[..16].to_owned()
        };
        let all = [hash(&[ball(20)]), hash(&[hills(30, -2.), hills(30, 0.)]), hash(&[arm(16)])];
        assert_eq!(all, ["f7d94527d1855446", "2f413f65199d5847", "96c81c716be9e492"]);
    }
}
