//! Squares in a square texture. All edges are powers of two, so a free square splits into four and
//! four free ones become one again.
/// The smallest square.
pub const TILE: u32 = 64;

/// The corner of a square in steps of `TILE`.
pub type Corner = [u16; 2];

pub struct Atlas {
    /// The free squares of each size, from the smallest to the whole texture.
    free: Vec<Vec<Corner>>,
}
fn level(size: u32) -> usize {
    (size / TILE).ilog2() as usize
}
impl Atlas {
    /// `edge` is a power of two and at least `TILE`.
    pub fn new(edge: u32) -> Self {
        let mut free = vec![vec![]; level(edge) + 1];
        free[level(edge)].push([0, 0]);
        Self { free }
    }
    /// A square of `size` texels, a power of two and at least `TILE`.
    pub fn take(&mut self, size: u32) -> Option<Corner> {
        let want = level(size);
        let mut from = (want..self.free.len()).find(|&l| !self.free[l].is_empty())?;
        let [x, y] = self.free[from].pop()?;
        while from > want {
            from -= 1;
            let half = 1 << from;
            self.free[from].extend([[x + half, y + half], [x, y + half], [x + half, y]]);
        }
        Some([x, y])
    }
    pub fn give(&mut self, corner: Corner, size: u32) {
        let (mut l, mut corner) = (level(size), corner);
        while l + 1 < self.free.len() {
            let edge = 1u16 << l;
            let base = corner.map(|v| v & !(2 * edge - 1));
            let others = [[0, 0], [edge, 0], [0, edge], [edge, edge]].map(|[x, y]| [base[0] + x, base[1] + y]);
            let list = &mut self.free[l];
            if others.iter().any(|o| *o != corner && !list.contains(o)) {
                break;
            }
            list.retain(|c| !others.contains(c));
            corner = base;
            l += 1;
        }
        self.free[l].push(corner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn squares_never_overlap_and_join_again() {
        let mut atlas = Atlas::new(1024);
        let mut held: Vec<(Corner, u32)> = vec![];
        let mut n = 7u32;
        for step in 0..4000 {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let size = TILE << (n >> 16 & 3);
            if n >> 28 < 9 {
                if let Some(c) = atlas.take(size) {
                    let e = (size / TILE) as u16;
                    for (o, s) in &held {
                        let s = (s / TILE) as u16;
                        let apart = |i: usize| c[i] + e <= o[i] || o[i] + s <= c[i];
                        assert!(apart(0) || apart(1), "{step}: {c:?} {size} on {o:?}");
                    }
                    assert!(c.iter().all(|v| v % e == 0 && v + e <= 16));
                    held.push((c, size));
                }
            } else if !held.is_empty() {
                let (c, size) = held.swap_remove((n >> 8) as usize % held.len());
                atlas.give(c, size);
            }
        }
        held.into_iter().for_each(|(c, size)| atlas.give(c, size));
        assert_eq!(atlas.take(1024), Some([0, 0]));
    }
    #[test]
    fn the_largest_first_fill_it_without_a_gap() {
        let mut atlas = Atlas::new(1024);
        for size in [512, 512, 512, 256, 256, 256, 128, 128, 128, 64, 64, 64, 64] {
            assert!(atlas.take(size).is_some(), "{size}");
        }
        assert_eq!(atlas.take(64), None);
    }
}
