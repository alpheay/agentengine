//! A 64-bit hash of simulation state.

/// Feeds numbers and text in a fixed order. The result depends only on the
/// values, never on memory layout, byte order, pointer size or the platform.
///
/// Each word is mixed with a reversible step, so two states that differ in a
/// single word always have different hashes. It is not meant to resist an attacker.
#[derive(Clone, Debug)]
pub struct StateHash(u64);

const PRIME: u64 = 0x9e37_79b9_7f4a_7c15;

impl Default for StateHash {
    fn default() -> Self {
        Self::new()
    }
}

impl StateHash {
    pub const fn new() -> Self {
        Self(0x5170_a7e5_eed0_0001)
    }

    #[inline]
    pub fn word(&mut self, word: u64) {
        let mixed = (self.0 ^ word).wrapping_mul(PRIME);
        self.0 = mixed ^ (mixed >> 32);
    }

    #[inline]
    pub fn int(&mut self, value: i64) {
        self.word(value as u64);
    }

    /// By bits, so `0.0` and `-0.0` differ. Every NaN counts as the same value:
    /// Intel and Arm processors make NaNs with different bits.
    #[inline]
    pub fn float(&mut self, value: f64) {
        self.word(if value.is_nan() { f64::NAN.to_bits() & (u64::MAX >> 1) } else { value.to_bits() });
    }

    #[inline]
    pub fn float32(&mut self, value: f32) {
        self.word(if value.is_nan() { 0x7fc0_0000 } else { u64::from(value.to_bits()) });
    }

    /// The length is part of the hash, so neighbouring texts cannot run together.
    pub fn bytes(&mut self, bytes: &[u8]) {
        self.word(bytes.len() as u64);
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.word(u64::from_le_bytes(word));
        }
    }

    pub fn finish(&self) -> u64 {
        let mut end = self.clone();
        end.word(PRIME);
        end.word(PRIME);
        end.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(feed: impl Fn(&mut StateHash)) -> u64 {
        let mut hash = StateHash::new();
        feed(&mut hash);
        hash.finish()
    }

    /// Fixed numbers: a hash recorded on one computer is compared on another.
    #[test]
    fn never_changes() {
        assert_eq!(hash(|_| ()), 0x616f_ab65_9ca2_5d88);
        let all = hash(|h| {
            h.int(-3);
            h.float(620.0);
            h.float32(0.1);
            h.bytes("Aster Vale".as_bytes());
        });
        assert_eq!(all, 0x59d1_d969_1128_b3c0);
    }

    #[test]
    fn tells_values_apart() {
        assert_ne!(hash(|h| h.float(0.0)), hash(|h| h.float(-0.0)));
        assert_eq!(hash(|h| h.float(f64::NAN)), hash(|h| h.float(-f64::NAN)));
        assert_eq!(hash(|h| h.float32(f32::NAN)), hash(|h| h.float32(-f32::NAN)));
        let split = |a: &str, b: &str| {
            hash(|h| {
                h.bytes(a.as_bytes());
                h.bytes(b.as_bytes());
            })
        };
        assert_ne!(split("ab", "c"), split("a", "bc"));
        assert_ne!(split("a", "b"), split("b", "a"));
        assert_ne!(hash(|h| h.bytes(b"a")), hash(|h| h.bytes(b"a\0")));
    }

    #[test]
    fn spreads_small_numbers() {
        let mut seen: Vec<u64> = (0..100_000).map(|i| hash(|h| h.int(i))).collect();
        seen.extend((0..100_000).map(|i| hash(|h| [0, i].iter().for_each(|v| h.int(*v)))));
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 200_000);
    }
}
