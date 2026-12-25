//! How large pictures can be side by side, so that a model that looks at them sees all of them as they are.
use crate::math::real;
use std::ops::RangeInclusive;

/// The long side of the largest picture that a model gets as it is. It makes larger ones smaller first.
pub const SIDE: u32 = 2576;
/// The most tokens that a picture costs, and so the most of it that is seen.
pub const TOKENS: u32 = 4784;

/// About how many tokens it costs to look at a picture: one for each 28 x 28 pixels.
pub fn tokens([width, height]: [u32; 2]) -> u32 {
    width.div_ceil(28) * height.div_ceil(28)
}

/// Rows of equally large pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub columns: usize,
    /// The size of each, without what is written below it.
    pub cell: [u32; 2],
}

impl Grid {
    /// `count` pictures of this `shape`, up to `most` times as large as that and as large as they can be seen together.
    /// `gap` is around each, and `label` is what a name needs below it.
    pub fn new(count: usize, shape: [f64; 2], most: f64, gap: u32, label: u32) -> Self {
        Self::within(1..=count.max(1), count, shape, most, gap, label)
    }
    /// The same with so many columns.
    pub fn in_columns(columns: usize, count: usize, shape: [f64; 2], most: f64, gap: u32, label: u32) -> Self {
        Self::within(columns..=columns, count, shape, most, gap, label)
    }
    fn within(columns: RangeInclusive<usize>, count: usize, shape: [f64; 2], most: f64, gap: u32, label: u32) -> Self {
        let count = count.max(1);
        let mut zoom = most;
        loop {
            let cell = shape.map(|side| ((side * zoom).round() as u32).max(1));
            let grids = columns.clone().filter_map(|columns| {
                let grid = Self { columns, cell };
                let [width, height] = grid.size(count, gap, label);
                let fits = width.max(height) <= SIDE && tokens([width, height]) <= TOKENS;
                // Few empty places, and rather wide than high.
                let form = real::log(f64::from(width) / f64::from(height) / 1.6).abs();
                fits.then_some((f64::from(tokens([width, height])) * (1. + 0.15 * form), grid))
            });
            match grids.min_by(|a, b| a.0.total_cmp(&b.0)) {
                Some((_, grid)) => return grid,
                // So many that nobody sees anything in them.
                None if zoom < most * 0.01 => {
                    return Self { columns: (*columns.end()).min(count.isqrt().max(1)), cell };
                }
                None => zoom *= 0.985,
            }
        }
    }
    /// Of all of them together.
    pub fn size(&self, count: usize, gap: u32, label: u32) -> [u32; 2] {
        let rows = count.div_ceil(self.columns) as u32;
        [self.columns as u32 * (self.cell[0] + gap) + gap, rows * (self.cell[1] + label + gap) + gap]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_large_as_they_can_be_seen() {
        for count in 1..60 {
            for shape in [[1280., 720.], [400., 400.], [300., 700.]] {
                let grid = Grid::new(count, shape, 1., 8, 26);
                let size = grid.size(count, 8, 26);
                assert!(size[0].max(size[1]) <= SIDE && tokens(size) <= TOKENS, "{count} {shape:?}: {size:?}");
                assert!(grid.cell[0] <= shape[0] as u32 && grid.columns <= count);
                // Whatever is not used is wasted, unless each is as large as it is.
                let full = grid.cell == shape.map(|side| side as u32);
                assert!(full || tokens(size) * 10 > TOKENS * 7, "{count} {shape:?}: {size:?} is small");
            }
        }
        assert_eq!(Grid::new(1, [1280., 720.], 1., 0, 0).cell, [1280, 720]);
        assert_eq!(tokens([1280, 720]), 1196);
    }
}
