//! One bit for every cell of a table, so that a search can look at 64 cells at once.

/// Rows of bits. A set bit is a cell that nobody can enter, and so is everything outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Bits {
    width: i32,
    height: i32,
    /// Words in one row.
    stride: usize,
    words: Vec<u64>,
}

impl Bits {
    /// All cells are blocked.
    pub fn new(width: i32, height: i32) -> Self {
        // At least one bit beyond the last cell stays set, which ends every scan.
        let stride = width as usize / 64 + 1;
        Self { width, height, stride, words: vec![u64::MAX; stride * height as usize] }
    }
    #[inline]
    pub fn blocked(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return true;
        }
        self.words[y as usize * self.stride + x as usize / 64] >> (x % 64) & 1 != 0
    }
    #[inline]
    pub fn set(&mut self, x: i32, y: i32, blocked: bool) {
        let word = &mut self.words[y as usize * self.stride + x as usize / 64];
        *word = *word & !(1 << (x % 64)) | u64::from(blocked) << (x % 64);
    }
    #[inline]
    fn word(&self, word: usize, y: i32) -> u64 {
        if y < 0 || y >= self.height { u64::MAX } else { self.words[y as usize * self.stride + word] }
    }

    /// From `x`, which is open, towards higher numbers: the next cell where a search has to stop. Either it
    /// is blocked, or a blocked cell beside the row has just ended there, so that a way to the side begins.
    #[inline]
    pub fn stop_after(&self, x: i32, y: i32) -> i32 {
        let mut word = x as usize / 64;
        // Only the cells after x. The shift in two steps allows for the last bit.
        let mut mask = u64::MAX << (x % 64) << 1;
        // The cell before the word, for the two rows beside this one.
        let mut before = [0, 0];
        loop {
            let mut stop = self.word(word, y);
            for (side, before) in [y - 1, y + 1].into_iter().zip(&mut before) {
                let bits = self.word(word, side);
                stop |= (bits << 1 | *before) & !bits;
                *before = bits >> 63;
            }
            stop &= mask;
            if stop != 0 {
                return (word * 64) as i32 + stop.trailing_zeros() as i32;
            }
            word += 1;
            mask = u64::MAX;
            if word == self.stride {
                return self.width;
            }
        }
    }

    /// The same towards lower numbers. Outside is -1.
    #[inline]
    pub fn stop_before(&self, x: i32, y: i32) -> i32 {
        let mut word = x as usize / 64;
        let mut mask = !(u64::MAX << (x % 64));
        // The cell after the word.
        let mut after = [0, 0];
        loop {
            let mut stop = self.word(word, y);
            for (side, after) in [y - 1, y + 1].into_iter().zip(&mut after) {
                let bits = self.word(word, side);
                stop |= (bits >> 1 | *after << 63) & !bits;
                *after = bits & 1;
            }
            stop &= mask;
            if stop != 0 {
                return (word * 64) as i32 + 63 - stop.leading_zeros() as i32;
            }
            if word == 0 {
                return -1;
            }
            word -= 1;
            mask = u64::MAX;
        }
    }

    /// Whether any cell from `from` to `to` in a row is blocked.
    #[inline]
    pub fn any(&self, from: i32, to: i32, y: i32) -> bool {
        if from < 0 || y < 0 || to >= self.width || y >= self.height {
            return true;
        }
        let (first, last) = (from as usize / 64, to as usize / 64);
        (first..=last).any(|word| {
            let mut bits = self.word(word, y);
            if word == first {
                bits &= u64::MAX << (from % 64);
            }
            if word == last {
                bits &= u64::MAX >> (63 - to % 64);
            }
            bits != 0
        })
    }
}

#[test]
fn scans_agree_with_a_look_at_every_cell() {
    let mut random = agentengine_world::Random::new(5);
    for (width, chance) in [(1, 0.2), (63, 0.02), (64, 0.05), (65, 0.02), (200, 0.01), (200, 0.3)] {
        let mut bits = Bits::new(width, 3);
        for (x, y) in (0..3).flat_map(|y| (0..width).map(move |x| (x, y))) {
            bits.set(x, y, random.chance(chance));
        }
        let stops = |x: i32, step: i32| {
            let begins = |y| bits.blocked(x - step, y) && !bits.blocked(x, y);
            bits.blocked(x, 1) || begins(0) || begins(2)
        };
        for x in 0..width {
            assert_eq!(bits.stop_after(x, 1), (x + 1..).find(|x| stops(*x, 1)).unwrap(), "after {x} of {width}");
            assert_eq!(bits.stop_before(x, 1), (0..x).rev().find(|x| stops(*x, -1)).unwrap_or(-1), "before {x}");
            for to in x..width {
                assert_eq!(bits.any(x, to, 1), (x..=to).any(|x| bits.blocked(x, 1)));
            }
        }
    }
}
