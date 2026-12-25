//! Which lamps reach which part of the picture. The space in front of the camera is cut into cells:
//! columns and rows of the picture, and slices of its depth that grow with the distance. A pixel
//! looks up its cell and adds only the lamps in there. `lamp_cell` in `lighting.wgsl` is the other
//! half of this file.

/// Columns, rows and slices.
pub const CELLS: [usize; 3] = [16, 9, 24];
/// The shader rounds differently. Each cell takes what lies this share of its size next to it.
const SLACK: f32 = 1e-3;

/// The light of one lamp in the space of the camera, which looks along -z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub center: [f32; 3],
    pub range: f32,
    pub cone: Option<Cone>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    pub axis: [f32; 3],
    pub sin: f32,
    pub cos: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// Half extents of the picture at distance 1.
    pub width: f32,
    pub height: f32,
    /// Its middle there.
    pub shift: [f32; 2],
    pub parallel: bool,
    pub near: f32,
    pub far: f32,
}

#[derive(Default)]
pub struct Grid {
    lens: Option<Lens>,
    lamps: Vec<Reach>,
    pairs: Vec<(u16, u16)>,
    /// Where the lamps of each cell start, counted in half words, and one more for the end. Then
    /// the numbers of the lamps, two per word.
    pub words: Vec<u32>,
    /// `slice = log2(depth) * [0] + [1]`, and beyond a depth of `[2]` there are no lamps.
    pub depth: [f32; 3],
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Grid {
    /// False if everything is as it was, so that `words` need no upload.
    pub fn fill(&mut self, lens: Lens, lamps: &[Reach]) -> bool {
        if self.lens == Some(lens) && self.lamps == lamps {
            return false;
        }
        self.lens = Some(lens);
        self.lamps.clear();
        self.lamps.extend_from_slice(lamps);
        self.pairs.clear();

        let [columns, rows, slices] = CELLS;
        let first = lamps.iter().map(|l| -l.center[2] - l.range).fold(f32::INFINITY, f32::min);
        let last = lamps.iter().map(|l| -l.center[2] + l.range).fold(0., f32::max);
        let far = last.clamp(lens.near, lens.far).max(lens.near * 1.001);
        let near = first.clamp(lens.near.max(far * 1e-3).min(far / 1.001), far / 1.001);
        let scale = slices as f32 / (far / near).log2();
        self.depth = [scale, -near.log2() * scale, far];
        // The first slice begins at the camera.
        let edge = |i: usize| if i == 0 { lens.near } else { near * (far / near).powf(i as f32 / slices as f32) };

        for (index, lamp) in lamps.iter().enumerate() {
            let [x, y, z] = lamp.center;
            let depth = -z;
            for slice in 0..slices {
                let (a, b) = (edge(slice) * (1. - SLACK), edge(slice + 1) * (1. + SLACK));
                let off = (a - depth).max(depth - b).max(0.);
                if off >= lamp.range {
                    continue;
                }
                let radius = (lamp.range * lamp.range - off * off).sqrt();
                // How far a line of the picture is from its middle at both ends of the slice.
                let (a1, b1) = if lens.parallel { (1., 1.) } else { (a, b) };
                // The lines of one direction between which the lamp lies, and how far each of the
                // strips between two lines is from its centre.
                let strips = |at: f32, half: f32, middle: f32, count: usize| {
                    let place = |v: f32| ((v - middle) / half * 0.5 + 0.5) * count as f32;
                    let (low, high) = (at - radius, at + radius);
                    let low = place((low / a1).min(low / b1)) - SLACK;
                    let high = place((high / a1).max(high / b1)) + SLACK;
                    let range = low.max(0.) as usize..(high.max(0.).ceil() as usize).min(count);
                    let bounds = move |i: usize| {
                        let line = |v: f32| middle + (v / count as f32 * 2. - 1.) * half;
                        let (low, high) = (line(i as f32 - SLACK), line(i as f32 + 1. + SLACK));
                        [(low * a1).min(low * b1), (high * a1).max(high * b1)]
                    };
                    (range, bounds)
                };
                let (across, wide) = strips(x, lens.width, lens.shift[0], columns);
                // Rows count from the top.
                let (down, tall) = strips(-y, lens.height, -lens.shift[1], rows);
                let square = |v: f32| v * v;
                for row in down {
                    let [top, bottom] = tall(row);
                    let above = square(off) + square((top + y).max(-y - bottom).max(0.));
                    if above >= square(lamp.range) {
                        continue;
                    }
                    for column in across.clone() {
                        let [left, right] = wide(column);
                        if above + square((left - x).max(x - right).max(0.)) >= square(lamp.range) {
                            continue;
                        }
                        if let Some(cone) = &lamp.cone {
                            // The ball around the cell against the cone.
                            let middle = [(left + right) * 0.5, -(top + bottom) * 0.5, -(a + b) * 0.5];
                            let half = [(right - left) * 0.5, (bottom - top) * 0.5, (b - a) * 0.5];
                            let ball = dot(half, half).sqrt();
                            let to = [middle[0] - x, middle[1] - y, middle[2] - z];
                            let along = dot(to, cone.axis);
                            let aside = (dot(to, to) - along * along).max(0.).sqrt();
                            if aside * cone.cos - along * cone.sin > ball {
                                continue;
                            }
                        }
                        let cell = (slice * rows + row) * columns + column;
                        self.pairs.push((cell as u16, index as u16));
                    }
                }
            }
        }

        // The lamps of a cell keep their order.
        let count = columns * rows * slices;
        let head = count + 1;
        self.words.clear();
        self.words.resize(head + self.pairs.len().div_ceil(2), 0);
        for (cell, _) in &self.pairs {
            self.words[*cell as usize + 1] += 1;
        }
        let mut start = 2 * head as u32;
        for word in &mut self.words[..head] {
            start += *word;
            *word = start;
        }
        let mut next = self.words[..count].to_vec();
        for (cell, lamp) in &self.pairs {
            let at = &mut next[*cell as usize];
            self.words[(*at / 2) as usize] |= u32::from(*lamp) << (16 * (*at & 1));
            *at += 1;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What the shader does for a point in the space of the camera.
    fn at(grid: &Grid, lens: &Lens, p: [f32; 3]) -> Vec<u32> {
        let depth = -p[2];
        if depth > grid.depth[2] {
            return vec![];
        }
        let w = if lens.parallel { 1. } else { depth };
        let place = |v: f32, count: usize| ((v * 0.5 + 0.5) * count as f32).clamp(0., count as f32 - 1.) as usize;
        let slice = (depth.log2() * grid.depth[0] + grid.depth[1]).clamp(0., CELLS[2] as f32 - 1.) as usize;
        let [x, y] = [p[0] / w - lens.shift[0], lens.shift[1] - p[1] / w];
        let (x, y) = (place(x / lens.width, CELLS[0]), place(y / lens.height, CELLS[1]));
        let cell = (slice * CELLS[1] + y) * CELLS[0] + x;
        let list = grid.words[cell]..grid.words[cell + 1];
        list.map(|i| grid.words[(i / 2) as usize] >> (16 * (i & 1)) & 0xffff).collect()
    }
    #[test]
    fn every_point_finds_the_lamps_that_reach_it() {
        let mut seed = 5u32;
        let mut random = move |low: f32, high: f32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            low + (high - low) * (seed >> 8) as f32 / 16_777_216.
        };
        for (parallel, shift) in [(false, [0.; 2]), (true, [0.; 2]), (false, [0.6, -0.4]), (true, [7., 5.])] {
            let size = if parallel { 12. } else { 1. };
            let lens = Lens { width: 1.2 * size, height: 0.7 * size, shift, parallel, near: 0.1, far: 90. };
            let mut lamps = vec![];
            for i in 0..300 {
                let center = [random(-30., 30.), random(-9., 9.), random(-80., 10.)];
                let mut axis = [random(-1., 1.), random(-1., 1.), random(-1., 1.)];
                let length = dot(axis, axis).sqrt();
                axis = axis.map(|v| v / length);
                let (sin, cos) = random(0.2, 1.9).sin_cos();
                let cone = (i % 2 == 0).then_some(Cone { axis, sin, cos });
                lamps.push(Reach { center, range: random(0.5, 14.), cone });
            }
            let mut grid = Grid::default();
            assert!(grid.fill(lens, &lamps));
            assert!(!grid.fill(lens, &lamps), "nothing changed");
            let (mut lit, mut listed) = (0, 0);
            for _ in 0..20_000 {
                let depth = random(0.1, 1.).powi(2) * 90.;
                let w = if parallel { 1. } else { depth };
                let [x, y] = [lens.width, lens.height].map(|half| random(-1., 1.) * half);
                let p = [(shift[0] + x) * w, (shift[1] + y) * w, -depth];
                let found = at(&grid, &lens, p);
                assert!(found.is_sorted());
                listed += found.len();
                for (i, l) in lamps.iter().enumerate() {
                    let to = [p[0] - l.center[0], p[1] - l.center[1], p[2] - l.center[2]];
                    let far = dot(to, to).sqrt();
                    if far < l.range && l.cone.is_none_or(|c| dot(to, c.axis) > far * c.cos) {
                        assert!(found.contains(&(i as u32)), "lamp {i} {l:?} misses {p:?}");
                        lit += 1;
                    }
                }
            }
            assert!(lit > 10_000 && listed < 4 * lit, "{lit} of {listed} are needed");
        }
    }
    #[test]
    fn a_picture_without_lamps_has_empty_cells() {
        let lens = Lens { width: 1., height: 1., shift: [0.; 2], parallel: false, near: 0.05, far: 4000. };
        let mut grid = Grid::default();
        grid.fill(lens, &[]);
        assert_eq!(grid.words.len(), CELLS.iter().product::<usize>() + 1);
        assert!(at(&grid, &lens, [0., 0., -1.]).is_empty());
        let behind = Reach { center: [0., 0., 50.], range: 9., cone: None };
        grid.fill(lens, &[behind]);
        assert!(at(&grid, &lens, [0., 0., -0.1]).is_empty());
    }
}
