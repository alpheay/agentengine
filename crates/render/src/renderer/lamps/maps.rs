//! Which lamp has which maps in the atlas, and which of them are drawn for the next picture.
//!
//! A map stays valid until the lamp, or something in the reach of one of its faces, has moved. All
//! faces of a map that are in use were drawn from the same place, and the shader looks them up from
//! there. So a map that waits for its turn is late, but never torn.
use super::atlas::{Atlas, Corner, TILE};
use crate::{NodeId, Refusal, pose::*};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Texels at the edge of a map that only the filter of its neighbour reads.
const BORDER: f64 = 4.;
/// The filter covers 6 x 6 texels, so its edge is at most this many texels wide on each side.
const WIDEST: f64 = 3.;
/// With less than this the texels show.
const NARROWEST: f64 = 1.5;
const LARGEST: u32 = 2048;
/// Between these widths in the picture, in pixels, a shadow appears.
const SMALL: [f64; 2] = [24., 40.];
/// Each level makes all maps smaller by a fourth root of 2.
const LEVELS: u32 = 28;
/// How many pictures a map waits for a larger place before all of them are packed anew.
const PATIENCE: u32 = 120;

/// The light of a lamp as a camera sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Unit axes, and those of the world for a lamp that shines everywhere.
    pub pose: Pose,
    pub near: f64,
    pub far: f64,
    /// Half the width of a cone at distance 1. None for the six faces of a cube.
    pub cone: Option<f64>,
}
/// From the space of a lamp to that of one of its faces: right, up and the distance along its
/// axis. `lamp_face` in `lighting.wgsl` does the same.
pub fn turn(face: usize, [x, y, z]: V3) -> V3 {
    match face {
        0 => [x, y, -z],
        1 => [-x, y, z],
        2 => [-z, y, -x],
        3 => [z, y, x],
        4 => [x, -z, -y],
        _ => [x, z, y],
    }
}
impl Shape {
    pub fn faces(&self) -> usize {
        if self.cone.is_some() { 1 } else { 6 }
    }
    /// Half the width of a map at distance 1, with its border.
    pub fn half(&self, size: u32) -> f64 {
        let size = f64::from(size);
        self.cone.unwrap_or(1.) * size / (size - 2. * BORDER)
    }
    /// The faces that light something in the picture through one of these boxes, one bit each.
    fn through(&self, boxes: &[Bounds], camera: &Frustum, half: f64) -> u8 {
        let reached = boxes.iter().fold(0, |faces, b| faces | self.touches(b, half));
        if reached == 0 { 0 } else { reached & self.seen(camera, half) }
    }
    /// The camera of one face, which looks along its -z.
    pub fn face(&self, face: usize) -> Pose {
        // The rows of `turn`, with the last one the other way round.
        let columns = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|axis| turn(face, axis));
        let axis = |row: usize, sign: f64| self.pose.turn(std::array::from_fn(|c| columns[c][row] * sign));
        Pose { axes: [axis(0, 1.), axis(1, 1.), axis(2, -1.)], origin: self.pose.origin }
    }
    /// The faces whose space meets a box, one bit each.
    pub fn touches(&self, b: &Bounds, half: f64) -> u8 {
        if b.distance(self.pose.origin) >= self.far {
            return 0;
        }
        let to = sub(b.center(), self.pose.origin);
        let extent = scale(sub(b.max, b.min), 0.5);
        let center = self.pose.axes.map(|a| dot(a, to));
        let extent = self.pose.axes.map(|a| (0..3).map(|i| (a[i] * extent[i]).abs()).sum::<f64>());
        (0..self.faces()).fold(0, |mask, face| {
            let ([x, y, t], [w, h, deep]) = (turn(face, center), turn(face, extent).map(f64::abs));
            let last = (t + deep).min(self.far);
            let meets = last > self.near && x.abs() - w <= half * last && y.abs() - h <= half * last;
            mask | u8::from(meets) << face
        })
    }
    /// The faces that light something in the picture, one bit each.
    pub fn seen(&self, camera: &Frustum, half: f64) -> u8 {
        let corners = camera.corners.map(|c| {
            let to = sub(c, self.pose.origin);
            self.pose.axes.map(|a| dot(a, to))
        });
        (0..self.faces()).fold(0, |mask, face| {
            let pose = self.face(face);
            let side = half * self.far;
            let mut ends = [self.pose.origin; 5];
            for (end, [x, y]) in ends.iter_mut().zip([[side, side], [-side, side], [side, -side], [-side, -side]]) {
                *end = pose.apply([x, y, -self.far]);
            }
            let apart = camera.planes.iter().any(|p| ends.iter().all(|e| dot(p.normal, *e) > p.d)) || {
                let c = corners.map(|c| turn(face, c));
                c.iter().all(|c| c[2] < 0.)
                    || c.iter().all(|c| c[2] > self.far)
                    || (0..2).any(|i| [1., -1.].iter().any(|s| c.iter().all(|c| s * c[i] > half * c[2])))
            };
            mask | u8::from(!apart) << face
        })
    }
    /// The same but for rounding.
    fn same(&self, o: &Self) -> bool {
        let near = |a: V3, b: V3, slack: f64| (0..3).all(|i| (a[i] - b[i]).abs() <= slack);
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a;
        close(self.near, o.near)
            && close(self.far, o.far)
            && self.cone.is_some() == o.cone.is_some()
            && self.cone.zip(o.cone).is_none_or(|(a, b)| close(a, b))
            && near(self.pose.origin, o.pose.origin, 1e-6 * self.far)
            && (0..3).all(|i| near(self.pose.axes[i], o.pose.axes[i], 1e-6))
    }
}

/// A lamp in the picture that asks for a shadow.
pub struct Wanted {
    pub node: NodeId,
    pub shape: Shape,
    /// Width of its light in the picture, in pixels, times its importance.
    pub pixels: f64,
    /// What it gets: how much of its shadow is there.
    pub strength: Result<f64, Refusal>,
    /// With more texels than this the filter would be narrower than the edge should be.
    most: u32,
    tile: u32,
}
impl Wanted {
    pub fn new(node: NodeId, shape: Shape, pixels: f64, softness: f64) -> Self {
        let texels = 2. * WIDEST * shape.cone.unwrap_or(1.) / softness.max(1e-6) + 2. * BORDER;
        let most = texels.clamp(f64::from(TILE / 2), f64::from(LARGEST)) as u32;
        Self { node, shape, pixels, strength: Ok(1.), most, tile: 0 }
    }
    fn size(&self) -> u32 {
        self.tile.min(self.most)
    }
}
/// How many faces [`Maps::smoky`] can find in these boxes. The sizes of the maps are not known yet, and the smallest have
/// the widest faces.
pub fn count_smoky(wanted: &[Wanted], boxes: &[Bounds], camera: &Frustum) -> u32 {
    let faces = |w: &Wanted| w.shape.through(boxes, camera, w.shape.half(TILE.min(w.most)));
    wanted.iter().map(|w| faces(w).count_ones()).sum()
}
/// The power of two below.
fn floor(texels: f64) -> u32 {
    1 << (texels.max(1.) as u32).ilog2()
}
/// The nearest power of two. One that is in use stays until it is clearly wrong.
fn nearest(texels: f64, current: Option<u32>) -> u32 {
    current.filter(|&c| (0.6..1.8).contains(&(texels / f64::from(c)))).unwrap_or_else(|| floor(texels * 2f64.sqrt()))
}
pub fn smooth(low: f64, high: f64, v: f64) -> f64 {
    let t = ((v - low) / (high - low)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// How much is left of something that makes room for one of this score.
pub fn fade(score: f64, first_out: f64) -> f64 {
    if first_out > 0. { smooth(first_out, first_out * 1.3, score) } else { 1. }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Face {
    /// Nothing that could be shown.
    Void,
    /// Something has moved since.
    Late,
    Ready,
}
pub struct Map {
    pub node: NodeId,
    /// From where it was drawn.
    pub shape: Shape,
    /// In texels, at most as large as the tile that holds it. 0 for one that is gone.
    pub size: u32,
    tile: u32,
    pub corners: [Corner; 6],
    faces: [Face; 6],
    /// The last picture that wanted it.
    used: u64,
    /// For how many pictures it has been late.
    pub waited: u32,
    /// How many faces this picture draws.
    pub drawn: u32,
}
impl Map {
    /// Half the width of the soft edge in texels.
    pub fn radius(&self, softness: f64) -> f64 {
        (softness * f64::from(self.size) / (2. * self.shape.half(self.size))).clamp(NARROWEST, WIDEST)
    }
}
/// A lamp with smoke in its light: its number among the wanted ones, its map, the faces with one bit each, and how much
/// there is of that shadow.
#[derive(Debug, PartialEq)]
pub struct Smoky {
    pub wanted: usize,
    pub map: usize,
    pub faces: u8,
    pub strength: f64,
}
/// A face to draw: the index of the map, and which face.
pub type Job = (usize, usize);

/// Becomes true if the commands that draw the maps are dropped before the card has done them.
struct Recording {
    lost: Arc<AtomicBool>,
    done: bool,
}
impl Recording {
    fn finish(mut self) {
        self.done = true;
    }
}
impl Drop for Recording {
    fn drop(&mut self) {
        if !self.done {
            self.lost.store(true, Ordering::Release);
        }
    }
}

pub struct Maps {
    edge: u32,
    atlas: Atlas,
    pub maps: Vec<Map>,
    level: u32,
    /// The lamps of the last picture without a budget, in the order in which they got their places, with the size of those.
    places: Option<Vec<(NodeId, u32, usize)>>,
    picture: u64,
    /// For how many pictures a map has asked in vain for a larger place.
    cramped: u32,
    last: Option<(Arc<AtomicBool>, Vec<(NodeId, usize)>)>,
}
impl Maps {
    /// `edge` is a power of two.
    pub fn new(edge: u32) -> Self {
        Self { edge, atlas: Atlas::new(edge), maps: vec![], level: 0, places: None, picture: 0, cramped: 0, last: None }
    }
    pub fn edge(&self) -> u32 {
        self.edge
    }
    pub fn find(&self, node: NodeId) -> Option<usize> {
        self.maps.iter().position(|m| m.node == node && m.size != 0)
    }
    /// How much of the atlas is taken.
    pub fn taken(&self) -> f32 {
        let area = |m: &Map| m.shape.faces() as f64 * f64::from(m.tile).powi(2);
        (self.maps.iter().map(area).sum::<f64>() / f64::from(self.edge).powi(2)) as f32
    }
    /// Something in these boxes has moved, came or went.
    pub fn disturb(&mut self, boxes: &[Bounds]) {
        for m in self.maps.iter_mut().filter(|m| m.size != 0) {
            let half = m.shape.half(m.size);
            for b in boxes {
                if !m.faces.contains(&Face::Ready) {
                    break;
                }
                let mask = m.shape.touches(b, half);
                for (i, face) in m.faces.iter_mut().enumerate() {
                    if mask >> i & 1 != 0 && *face == Face::Ready {
                        *face = Face::Late;
                    }
                }
            }
        }
    }
    /// The zero of all places has moved by this much. What rounding makes of that is drawn again.
    pub fn shift(&mut self, by: V3) {
        for m in &mut self.maps {
            m.shape.pose.origin = sub(m.shape.pose.origin, by);
            m.faces.iter_mut().filter(|f| **f == Face::Ready).for_each(|f| *f = Face::Late);
        }
    }
    /// Calls the function that it returns when the card has drawn the jobs of this picture. If that
    /// never happens, the next picture draws them.
    pub fn sent(&mut self, jobs: &[Job]) -> impl FnOnce() + Send + use<> {
        let lost = Arc::new(AtomicBool::new(false));
        self.last = Some((lost.clone(), jobs.iter().map(|&(map, face)| (self.maps[map].node, face)).collect()));
        let recording = Recording { lost, done: false };
        move || recording.finish()
    }
    /// Whether nothing in the atlas is worth keeping, apart from what these jobs draw.
    pub fn only(&self, jobs: &[Job]) -> bool {
        let used = |m: &Map| m.faces.iter().filter(|f| **f != Face::Void).count();
        self.maps.iter().filter(|m| m.size != 0).map(used).sum::<usize>() == jobs.len()
    }
    /// The faces that light something in the picture through one of these boxes, `most` of them. The largest lamps come
    /// first. If some get none, those that are hardly larger have a weaker one, so that nothing jumps while the sizes
    /// change. It does jump when smoke gets into a face for which there is no room. It depends only on this picture, after
    /// [`choose`](Self::choose).
    pub fn smoky(&self, wanted: &[Wanted], boxes: &[Bounds], camera: &Frustum, most: usize) -> Vec<Smoky> {
        let mut all: Vec<Smoky> = Vec::new();
        for (i, w) in wanted.iter().enumerate().filter(|(_, w)| w.strength.is_ok()) {
            let Some(map) = self.find(w.node).filter(|_| !boxes.is_empty()) else { continue };
            let Map { shape, size, .. } = &self.maps[map];
            let faces = shape.through(boxes, camera, shape.half(*size));
            if faces != 0 {
                all.push(Smoky { wanted: i, map, faces, strength: 1. });
            }
        }
        all.sort_by(|a, b| wanted[b.wanted].pixels.total_cmp(&wanted[a.wanted].pixels));
        let mut count = 0;
        let fits = |s: &&Smoky| {
            count += s.faces.count_ones() as usize;
            count <= most
        };
        let fit = all.iter().take_while(fits).count();
        if let Some(out) = all.get(fit).map(|s| wanted[s.wanted].pixels) {
            all.truncate(fit);
            all.iter_mut().for_each(|s| s.strength = fade(wanted[s.wanted].pixels, out));
        }
        all
    }
    /// The maps were not drawn after all.
    pub fn forget(&mut self, jobs: &[Job]) {
        jobs.iter().for_each(|&(map, face)| self.maps[map].faces[face] = Face::Void);
    }

    /// Give each lamp its maps and list those to draw. `budget` limits how many of them may only
    /// be late. Without one the maps follow from the lamps of this picture alone, whatever was
    /// drawn before. The lamps must be different ones.
    pub fn choose(&mut self, wanted: &mut [Wanted], camera: &Frustum, budget: Option<u32>) -> Vec<Job> {
        self.picture += 1;
        let afresh = budget.is_none();
        let same = |a: &Shape, b: &Shape| if afresh { a == b } else { a.same(b) };
        if let Some((lost, faces)) = self.last.take()
            && lost.load(Ordering::Acquire)
        {
            for (node, face) in faces {
                if let Some(i) = self.find(node) {
                    self.maps[i].faces[face] = Face::Void;
                }
            }
        }
        self.maps.retain(|m| m.size != 0);
        self.maps.iter_mut().for_each(|m| m.drawn = 0);
        let known: Vec<Option<usize>> = wanted.iter().map(|w| self.find(w.node)).collect();
        self.sizes(wanted, &known, afresh);

        // The largest in the picture come first.
        let mut order: Vec<usize> = (0..wanted.len()).filter(|&i| wanted[i].strength.is_ok()).collect();
        order.sort_by(|&a, &b| wanted[b].pixels.total_cmp(&wanted[a].pixels));
        let seen: Vec<u8> = wanted
            .iter()
            .map(|w| if w.strength.is_ok() { w.shape.seen(camera, w.shape.half(w.size())) } else { 0 })
            .collect();
        let place = |&i: &usize| (wanted[i].node, wanted[i].tile, wanted[i].shape.faces());
        let places = afresh.then(|| order.iter().map(place).collect());
        let is_known = self.places == places;
        self.places = places;
        if afresh && !is_known {
            return self.pack(wanted, &order, &seen);
        }
        for &i in &order {
            if let Some(m) = known[i] {
                self.maps[m].used = self.picture;
            }
        }
        // A face that got late while nobody saw it is as good as none.
        for (i, m) in self.maps.iter_mut().enumerate() {
            let seen = known.iter().position(|k| *k == Some(i)).map_or(0, |w| seen[w]);
            for (f, face) in m.faces.iter_mut().enumerate() {
                if *face == Face::Late && seen >> f & 1 == 0 {
                    *face = Face::Void;
                }
            }
        }

        let mut jobs = vec![];
        let mut later: Vec<(f64, usize, usize)> = vec![];
        for &i in &order {
            let (w, mask) = (&wanted[i], seen[i]);
            let Some(index) = known[i].filter(|&m| self.maps[m].shape.faces() == w.shape.faces()) else {
                if let Some(index) = known[i] {
                    // From a cone to a lamp that shines everywhere, or back.
                    self.release(index);
                }
                // In a hurry a smaller place is good enough. It grows when there is one.
                let mut tile = w.tile;
                let corners = loop {
                    match self.take(tile, w.shape.faces()) {
                        Some(corners) => break corners,
                        None if tile > TILE => tile /= 2,
                        None => return self.pack(wanted, &order, &seen),
                    }
                };
                self.maps.push(Map {
                    node: w.node,
                    shape: w.shape,
                    size: tile.min(w.most),
                    tile,
                    corners,
                    faces: [Face::Void; 6],
                    used: self.picture,
                    waited: 0,
                    drawn: 0,
                });
                self.draw(self.maps.len() - 1, w.shape, mask, true, &mut jobs);
                continue;
            };
            let m = &mut self.maps[index];
            let any = |kind| (0..6).any(|f| mask >> f & 1 != 0 && m.faces[f] == kind);
            let changed = !same(&m.shape, &w.shape) || m.size != w.size();
            if any(Face::Void) {
                if changed {
                    self.resize(index, w);
                }
                self.draw(index, w.shape, mask, changed, &mut jobs);
            } else if mask != 0 && (changed || any(Face::Late)) {
                later.push((w.pixels * f64::from(1 + m.waited), i, index));
            } else {
                m.waited = 0;
            }
        }
        later.sort_by(|a, b| b.0.total_cmp(&a.0));
        let budget = budget.map_or(usize::MAX, |b| b as usize);
        let mut cramped = false;
        for (_, i, index) in later {
            let w = &wanted[i];
            if jobs.len() >= budget {
                self.maps[index].waited += 1;
                continue;
            }
            let moved = !same(&self.maps[index].shape, &w.shape);
            let resized = self.maps[index].size != w.size() && self.resize(index, w);
            cramped |= self.maps[index].tile < w.tile;
            self.draw(index, w.shape, seen[i], moved || resized, &mut jobs);
        }
        self.cramped = if cramped { self.cramped + 1 } else { 0 };
        if self.cramped > PATIENCE {
            return self.pack(wanted, &order, &seen);
        }
        jobs
    }
    /// Choose the size of every map so that all fit, or refuse those that come last. If not `afresh`, the maps that are in
    /// use keep theirs for a while.
    fn sizes(&mut self, wanted: &mut [Wanted], known: &[Option<usize>], afresh: bool) {
        for w in &mut *wanted {
            let strength = smooth(SMALL[0], SMALL[1], w.pixels);
            w.strength = if strength > 0. { Ok(strength) } else { Err(Refusal::TooSmall) };
        }
        let edge = self.edge;
        let size = |w: &Wanted, map: Option<usize>, level: u32| {
            let texels = w.pixels * (-f64::from(level) / 4.).exp2();
            let largest = w.most.next_power_of_two().min(edge / 2).max(TILE);
            nearest(texels, map.filter(|_| !afresh).map(|m| self.maps[m].tile)).clamp(TILE, largest)
        };
        let space = f64::from(edge).powi(2);
        let area = |level: u32| -> f64 {
            let some = wanted.iter().zip(known).filter(|(w, _)| w.strength.is_ok());
            some.map(|(w, m)| w.shape.faces() as f64 * f64::from(size(w, *m, level)).powi(2)).sum()
        };
        let mut level = if afresh { 0 } else { self.level };
        while level < LEVELS && area(level) > space {
            level += 1;
        }
        // Grow again only with some room to spare, or the sizes would go up and down.
        while level > 0 && area(level - 1) <= 0.8 * space {
            level -= 1;
        }
        let sizes: Vec<u32> = wanted.iter().zip(known).map(|(w, m)| size(w, *m, level)).collect();
        let full = area(level) > space;
        self.level = level;
        for (w, size) in wanted.iter_mut().zip(sizes) {
            w.tile = size;
        }
        if !full {
            return;
        }
        let mut order: Vec<usize> = (0..wanted.len()).filter(|&i| wanted[i].strength.is_ok()).collect();
        order.sort_by(|&a, &b| wanted[b].pixels.total_cmp(&wanted[a].pixels));
        let mut left = space;
        let mut out = None;
        for i in order.iter().copied() {
            let w = &mut wanted[i];
            left -= w.shape.faces() as f64 * f64::from(w.tile).powi(2);
            if left < 0. || out.is_some() {
                out.get_or_insert(w.pixels);
                w.strength = Err(Refusal::AtlasFull);
            }
        }
        for i in order {
            let w = &mut wanted[i];
            if let Ok(strength) = &mut w.strength {
                *strength *= fade(w.pixels, out.unwrap_or(0.));
                if *strength == 0. {
                    w.strength = Err(Refusal::AtlasFull);
                }
            }
        }
    }
    /// Places for all faces of one map. Maps that no lamp of this picture uses make room, the
    /// oldest first.
    fn take(&mut self, size: u32, faces: usize) -> Option<[Corner; 6]> {
        loop {
            let mut corners = [[0; 2]; 6];
            let got = (0..faces).take_while(|&i| self.atlas.take(size).map(|c| corners[i] = c).is_some()).count();
            if got == faces {
                return Some(corners);
            }
            corners[..got].iter().for_each(|c| self.atlas.give(*c, size));
            let unused = |m: &Map| m.used != self.picture && m.size != 0;
            let old = (0..self.maps.len()).filter(|&i| unused(&self.maps[i])).min_by_key(|&i| self.maps[i].used)?;
            self.release(old);
        }
    }
    /// The entry stays for the rest of the picture, because others are known by their index.
    fn release(&mut self, index: usize) {
        let m = &mut self.maps[index];
        m.size = 0;
        m.corners[..m.shape.faces()].iter().for_each(|c| self.atlas.give(*c, m.tile));
        m.tile = 0;
    }
    /// False if there is no place for the new size. Then the map stays where it is.
    fn resize(&mut self, index: usize, w: &Wanted) -> bool {
        let (size, m) = (w.tile, &mut self.maps[index]);
        let (old, faces, corners) = (m.tile, m.shape.faces(), m.corners);
        if old == size {
            m.size = w.size();
            return true;
        }
        // A smaller one fits into its old place. A larger one gives that away only when it has a new one.
        let mut place = None;
        if size > old {
            let Some(found) = self.take(size, faces) else { return false };
            place = Some(found);
        }
        corners[..faces].iter().for_each(|c| self.atlas.give(*c, old));
        let place =
            place.or_else(|| self.take(size, faces)).expect("a smaller map fits into the place of a larger one");
        let m = &mut self.maps[index];
        (m.corners, m.tile, m.size, m.faces) = (place, size, w.size(), [Face::Void; 6]);
        true
    }
    /// Draw the faces of `mask`: all of them from a new place, or only those that are not ready.
    fn draw(&mut self, index: usize, shape: Shape, mask: u8, all: bool, jobs: &mut Vec<Job>) {
        let m = &mut self.maps[index];
        if all {
            m.shape = shape;
            m.faces = [Face::Void; 6];
        }
        m.waited = 0;
        for (f, face) in m.faces.iter_mut().enumerate().filter(|(f, _)| mask >> f & 1 != 0) {
            if *face != Face::Ready {
                *face = Face::Ready;
                m.drawn += 1;
                jobs.push((index, f));
            }
        }
    }
    /// Begin with an empty atlas. The largest maps come first, so there are no gaps.
    fn pack(&mut self, wanted: &[Wanted], order: &[usize], seen: &[u8]) -> Vec<Job> {
        let mut order = order.to_vec();
        order.sort_by_key(|&i| std::cmp::Reverse(wanted[i].tile));
        (self.atlas, self.cramped) = (Atlas::new(self.edge), 0);
        self.maps.clear();
        let mut jobs = vec![];
        for i in order {
            let w = &wanted[i];
            let corners = self.take(w.tile, w.shape.faces()).expect("`sizes` leaves only what fits");
            self.maps.push(Map {
                node: w.node,
                shape: w.shape,
                size: w.size(),
                tile: w.tile,
                corners,
                faces: [Face::Void; 6],
                used: self.picture,
                waited: 0,
                drawn: 0,
            });
            self.draw(self.maps.len() - 1, w.shape, seen[i], true, &mut jobs);
        }
        jobs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Node, Scene};
    fn nodes(n: usize) -> Vec<NodeId> {
        let mut scene = Scene::new();
        (0..n).map(|_| scene.add(Node::default())).collect()
    }
    fn omni(at: V3, far: f64) -> Shape {
        Shape { pose: Pose { origin: at, ..Default::default() }, near: far / 64., far, cone: None }
    }
    fn camera(eye: V3) -> Frustum {
        Frustum::new(&Pose { origin: eye, ..Default::default() }, 1.2, 0.7, [0.; 2], 0.05, 500., false)
    }
    fn wanted(ids: &[NodeId], shape: impl Fn(usize) -> Shape, pixels: impl Fn(usize) -> f64) -> Vec<Wanted> {
        ids.iter().enumerate().map(|(i, id)| Wanted::new(*id, shape(i), pixels(i), 0.01)).collect()
    }
    fn cube(center: V3, half: f64) -> Bounds {
        Bounds { min: sub(center, [half; 3]), max: add(center, [half; 3]) }
    }

    #[test]
    fn a_face_is_a_camera_that_looks_along_it() {
        let lamp = Pose { axes: [[0., 0., -1.], [0., 1., 0.], [1., 0., 0.]], origin: [3., 4., 5.] };
        let shape = Shape { pose: lamp, near: 0.1, far: 10., cone: None };
        let point = [1.5, -2.5, 0.5];
        for face in 0..6 {
            let pose = shape.face(face);
            assert!(!pose.mirrored());
            let [x, y, t] = turn(face, lamp.inverse().apply(point));
            let seen = pose.inverse().apply(point);
            assert!(length(sub(seen, [x, y, -t])) < 1e-12, "{face}: {seen:?}");
        }
    }
    #[test]
    fn a_box_is_drawn_on_the_faces_that_see_it() {
        let shape = omni([0.; 3], 10.);
        assert_eq!(shape.touches(&cube([0., 0., -5.], 0.5), 1.), 1);
        assert_eq!(shape.touches(&cube([5., 0., 0.], 0.5), 1.), 1 << 3);
        assert_eq!(shape.touches(&cube([0., 5., -5.], 0.5), 1.), 1 | 1 << 5);
        assert_eq!(shape.touches(&cube([0.; 3], 0.5), 1.), 0b11_1111);
        assert_eq!(shape.touches(&cube([0., 0., -11.], 0.5), 1.), 0);
    }
    #[test]
    fn standing_lamps_are_drawn_once() {
        let ids = nodes(6);
        let make = || wanted(&ids, |i| omni([i as f64 * 4. - 10., 0., -20.], 8.), |_| 500.);
        let mut maps = Maps::new(4096);
        let eye = camera([0.; 3]);
        assert!(maps.choose(&mut make(), &eye, Some(1)).len() > 6, "a first map ignores the budget");
        assert!(maps.choose(&mut make(), &eye, Some(1)).is_empty());
        // Something moved in front of the first lamp, out of reach of the others.
        maps.disturb(&[cube([-16., 0., -20.], 0.5)]);
        let jobs = maps.choose(&mut make(), &eye, Some(64));
        assert_eq!(jobs, [(maps.find(ids[0]).unwrap(), 2)]);
        assert!(maps.choose(&mut make(), &eye, Some(64)).is_empty());
    }
    #[test]
    fn moving_lamps_take_turns() {
        let ids = nodes(20);
        let mut maps = Maps::new(4096);
        let eye = camera([0.; 3]);
        let mut turns = vec![0; ids.len()];
        for step in 0..60 {
            let place = |i: usize| omni([i as f64 - 10. + 0.01 * f64::from(step), 0., -30.], 8.);
            let jobs = maps.choose(&mut wanted(&ids, place, |i| 200. + 20. * i as f64), &eye, Some(12));
            if step > 0 {
                assert!(jobs.len() < 12 + 6, "{}", jobs.len());
                for (i, id) in ids.iter().enumerate() {
                    turns[i] += u32::from(jobs.iter().any(|j| maps.maps[j.0].node == *id));
                }
            }
        }
        assert!(turns.iter().all(|n| *n > 2), "{turns:?}");
        assert!(turns[19] > turns[0], "{turns:?}");
    }
    #[test]
    fn lost_commands_are_drawn_again() {
        let ids = nodes(1);
        let make = || wanted(&ids, |_| omni([0., 0., -20.], 8.), |_| 500.);
        let mut maps = Maps::new(1024);
        let eye = camera([0.; 3]);
        let jobs = maps.choose(&mut make(), &eye, None);
        drop(maps.sent(&jobs));
        let again = maps.choose(&mut make(), &eye, None);
        assert_eq!(again, jobs);
        maps.sent(&again)();
        assert!(maps.choose(&mut make(), &eye, None).is_empty());
    }
    #[test]
    fn maps_without_a_budget_follow_from_their_lamps() {
        let ids = nodes(9);
        let eye = camera([0.; 3]);
        let list =
            |pixels: f64| wanted(&ids, |i| omni([i as f64 * 4. - 16., 0., -20.], 8.), |i| pixels + 40. * i as f64);
        let seen = |maps: &Maps| -> Vec<_> { maps.maps.iter().map(|m| (m.node, m.shape, m.size, m.corners)).collect() };
        let mut fresh = Maps::new(2048);
        let jobs = fresh.choose(&mut list(300.), &eye, None);
        // Larger ones, smaller ones and those of a window came before.
        for (pixels, budget) in [(900., None), (170., None), (500., Some(64))] {
            let mut maps = Maps::new(2048);
            maps.choose(&mut list(pixels), &eye, budget);
            assert_eq!(maps.choose(&mut list(300.), &eye, None), jobs);
            assert_eq!(seen(&maps), seen(&fresh), "after {pixels}");
            assert!(maps.choose(&mut list(301.), &eye, None).is_empty(), "nothing has changed");
        }
    }
    #[test]
    fn smoke_counts_only_for_lamps_that_it_reaches() {
        let ids = nodes(12);
        let mut maps = Maps::new(4096);
        let eye = camera([0.; 3]);
        let mut list = wanted(&ids, |i| omni([i as f64 * 20. - 110., 0., -120.], 8.), |i| 200. + 100. * i as f64);
        maps.choose(&mut list, &eye, None);
        let smoke = |x: f64| cube([x, 0., -124.], 0.5);
        assert!(maps.smoky(&list, &[], &eye, 32).is_empty());
        assert!(maps.smoky(&list, &[smoke(-100.)], &eye, 32).is_empty(), "between two lamps");
        // Behind the lamp from the camera, so in one of its faces.
        let one = maps.smoky(&list, &[smoke(-110.)], &eye, 32);
        assert_eq!(one, [Smoky { wanted: 0, map: maps.find(ids[0]).unwrap(), faces: 1, strength: 1. }]);
        // The largest come first, and the last of them fade.
        let all: Vec<_> = (0..12).map(|i| smoke(f64::from(i) * 20. - 110.)).collect();
        let some = maps.smoky(&list, &all, &eye, 5);
        assert_eq!(some.iter().map(|s| s.wanted).collect::<Vec<_>>(), [11, 10, 9, 8, 7]);
        assert!(some[0].strength > some[4].strength && some[4].strength > 0., "{some:?}");
    }
    #[test]
    fn a_full_atlas_fades_its_last_shadows() {
        // 256 of the smallest maps, so 42 lamps.
        let ids = nodes(60);
        let mut maps = Maps::new(1024);
        let eye = camera([0.; 3]);
        let mut before: Option<Vec<f64>> = None;
        for step in 0..200 {
            // Everybody gets smaller or larger at a different pace.
            let pixels = |i: usize| 300. + 10. * i as f64 + 2. * f64::from(step) * ((i * 7 % 11) as f64 - 5.) / 5.;
            let mut list = wanted(&ids, |i| omni([i as f64 - 30., 0., -40.], 8.), pixels);
            maps.choose(&mut list, &eye, None);
            let now: Vec<f64> = list.iter().map(|w| w.strength.unwrap_or(0.)).collect();
            let shown = now.iter().filter(|s| **s > 0.).count();
            assert!((25..=42).contains(&shown), "{shown}");
            assert!(maps.taken() <= 1.);
            if let Some(before) = before {
                let jump = now.iter().zip(&before).map(|(a, b)| (a - b).abs()).fold(0., f64::max);
                assert!(jump < 0.1, "{step}: {jump}");
            }
            before = Some(now);
        }
    }
    #[test]
    fn maps_never_share_a_place() {
        let ids = nodes(90);
        let mut maps = Maps::new(2048);
        let mut seed = 3u32;
        for step in 0..300 {
            let mut random = || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                f64::from(seed >> 8) / 16_777_216.
            };
            let some: Vec<_> = ids.iter().copied().filter(|_| random() < 0.4).collect();
            let sizes: Vec<_> = some.iter().map(|_| 30. + 2000. * random().powi(3)).collect();
            let shape = |i: usize| Shape {
                cone: i.is_multiple_of(3).then_some(0.5),
                ..omni([i as f64 - 20., 0., -40. - f64::from(step % 7)], 8.)
            };
            let mut list = wanted(&some, shape, |i| sizes[i]);
            let jobs = maps.choose(&mut list, &camera([0.; 3]), Some(20));
            let mut taken = vec![None; 32 * 32];
            for (index, m) in maps.maps.iter().enumerate().filter(|(_, m)| m.size != 0) {
                for corner in &m.corners[..m.shape.faces()] {
                    let edge = (m.tile / TILE) as usize;
                    for y in 0..edge {
                        for x in 0..edge {
                            let cell = &mut taken[(corner[1] as usize + y) * 32 + corner[0] as usize + x];
                            assert_eq!(cell.replace(index), None, "{step}");
                        }
                    }
                }
            }
            for w in list.iter().filter(|w| w.strength.is_ok()) {
                let m = &maps.maps[maps.find(w.node).expect("a map for every lamp that gets one")];
                let seen = w.shape.seen(&camera([0.; 3]), w.shape.half(m.size));
                assert!((0..6).all(|f| seen >> f & 1 == 0 || m.faces[f] != Face::Void), "{step}");
            }
            assert!(jobs.iter().all(|&(m, f)| maps.maps[m].size != 0 && maps.maps[m].faces[f] == Face::Ready));
        }
    }
}
