use agentengine_core::math::real;
use agentengine_core::{Vec2, Vec3};
use agentengine_reflect::Reflect;

/// Random numbers that belong to the state, so a replay draws the same ones.
///
/// Give each system its own with [`fork`](Self::fork). Then a new use in one does not change what
/// happens in the others.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
pub struct Random {
    #[reflect(memory)]
    state: u64,
}

impl Random {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }
    /// Another sequence, which depends on this one and the name.
    pub fn fork(&mut self, name: &str) -> Self {
        let mix = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        Self { state: name.bytes().fold(self.bits(), mix) }
    }
    /// SplitMix64.
    pub fn bits(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.state ^ (self.state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// From 0 to 1, without 1.
    pub fn unit(&mut self) -> f64 {
        (self.bits() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn range(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }
    /// From `low` to `high`, both included.
    pub fn whole(&mut self, low: i64, high: i64) -> i64 {
        let count = high.wrapping_sub(low) as u64;
        match count.checked_add(1) {
            _ if high < low => low,
            Some(count) => low.wrapping_add(((u128::from(self.bits()) * u128::from(count)) >> 64) as i64),
            None => self.bits() as i64,
        }
    }
    pub fn chance(&mut self, probability: f64) -> bool {
        self.unit() < probability
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        let last = items.len().checked_sub(1)?;
        items.get(self.whole(0, last as i64) as usize)
    }
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.whole(0, i as i64) as usize);
        }
    }
    /// A direction in the plane, of length 1.
    pub fn direction2(&mut self) -> Vec2 {
        let angle = self.unit() * std::f64::consts::TAU;
        Vec2::new(real::cos(angle) as f32, real::sin(angle) as f32)
    }
    /// A direction in space, of length 1.
    pub fn direction(&mut self) -> Vec3 {
        let (z, around) = (self.range(-1., 1.), self.direction2());
        let side = (1. - z * z).max(0.).sqrt() as f32;
        Vec3::new(around.x * side, around.y * side, z as f32)
    }
}
