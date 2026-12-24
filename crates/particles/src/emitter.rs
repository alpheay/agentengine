//! What the state knows about particles: which effect runs where, and since when.
use agentengine_core::{Color, Vec3};
use agentengine_reflect::Reflect;
use agentengine_world::{Component, Entity, Transform, Types, World};
use std::borrow::Cow;

/// Shows a particle effect at the place of its entity. The particles themselves belong to the picture.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Emitter {
    /// Its name, such as `fire`.
    pub effect: String,
    /// Turned off, it emits nothing and lets the particles that live fade out.
    pub on: bool,
    /// Another number gives other particles.
    pub seed: u32,
    /// 2 runs twice as fast, and at 0 everything stands still.
    #[reflect(min = 0, max = 100)]
    pub speed: f32,
    /// Times the scale of the transform.
    #[reflect(min = 0, max = 10000)]
    pub scale: f32,
    /// Multiplies the colour of all particles.
    pub tint: Color,
    /// The tick at which it started. An effect without `loop` that started long ago is over.
    pub since: u64,
    /// The tick from which it emits nothing more.
    pub until: Option<u64>,
    /// The height of the ground in the world, for effects that collide with something. It takes the place of the planes
    /// that the effect brings along.
    pub floor: Option<f32>,
    /// In a flat world: over the images and shapes up to this layer, and under those above it. Without it they are over
    /// all of them.
    pub layer: Option<i32>,
    /// Particles on top of those of the effect. Use [`burst`](Self::burst).
    pub bursts: Vec<Extra>,
    /// The tick at which [`sweep`] removes the entity.
    pub remove_at: Option<u64>,
}

/// Particles that every emitter of an effect gives at once, unless it comes `after` another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub struct Extra {
    pub tick: u64,
    pub count: u32,
    /// How many there were before, so that old ones can be forgotten.
    #[reflect(default)]
    pub before: u64,
}

impl Default for Emitter {
    fn default() -> Self {
        Self {
            effect: String::new(),
            on: true,
            seed: 0,
            speed: 1.,
            scale: 1.,
            tint: Color::WHITE,
            since: 0,
            until: None,
            floor: None,
            layer: None,
            bursts: Vec::new(),
            remove_at: None,
        }
    }
}

/// As many extra bursts as the state remembers.
const REMEMBERED: usize = 16;

impl Emitter {
    /// An effect that starts at this tick, which is the present one.
    pub fn new(effect: &str, tick: u64) -> Self {
        Self { effect: effect.into(), since: tick, ..Self::default() }
    }
    pub fn seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }
    pub fn tint(mut self, tint: Color) -> Self {
        self.tint = tint;
        self
    }
    pub fn floor(mut self, height: f32) -> Self {
        self.floor = Some(height);
        self
    }
    pub fn layer(mut self, layer: i32) -> Self {
        self.layer = Some(layer);
        self
    }
    /// The same within the limits of its fields, whatever a program has put into them.
    pub(crate) fn sane(&self) -> Cow<'_, Self> {
        let within = |v: f32, most: f32| if v > 0. { v.min(most) } else { 0. };
        // Far beyond every game, and far from the end of the numbers.
        let late = 1 << 50;
        let mut own = Cow::Borrowed(self);
        let (speed, scale) = (within(self.speed, 100.), within(self.scale, 10000.));
        if (speed, scale) != (self.speed, self.scale) {
            (own.to_mut().speed, own.to_mut().scale) = (speed, scale);
        }
        if self.since > late || self.until.is_some_and(|until| until > late) {
            own.to_mut().since = self.since.min(late);
            own.to_mut().until = self.until.map(|until| until.min(late));
        }
        if self.floor.is_some_and(|height| !height.is_finite()) {
            own.to_mut().floor = None;
        }
        if !self.tint.to_array().iter().all(|v| v.is_finite()) {
            own.to_mut().tint = Color::WHITE;
        }
        own
    }
    /// Once more from the beginning. What still flies fades out.
    pub fn restart(&mut self, tick: u64) {
        (self.since, self.until, self.on) = (tick, None, true);
        self.bursts.clear();
    }
    pub fn stop(&mut self, tick: u64) {
        self.until = Some(self.until.map_or(tick, |until| until.min(tick)));
    }
    /// Give `count` particles more, now.
    pub fn burst(&mut self, tick: u64, count: u32) {
        let before = self.bursts.last().map_or(0, |last| last.before + u64::from(last.count));
        self.bursts.push(Extra { tick, count, before });
        if self.bursts.len() > REMEMBERED {
            self.bursts.remove(0);
        }
    }
}

/// Play an effect once at a place, such as an explosion. The new entity has no name, and [`sweep`] removes it
/// 600 ticks later. An effect with `loop` has to be stopped before.
pub fn play(world: &mut World, effect: &str, position: Vec3, tick: u64) -> Entity {
    let entity = world.spawn_unnamed();
    // Two explosions at the same moment should not look the same.
    let seed = (entity.index() as u32).wrapping_mul(0x9e37_79b9) ^ tick as u32;
    let emitter = Emitter { remove_at: Some(tick + 600), ..Emitter::new(effect, tick).seed(seed) };
    world.with(entity, Transform::at(position)).with(entity, emitter);
    entity
}

/// Remove the entities whose effects are over. Call it once in every step.
pub fn sweep(world: &mut World, tick: u64) {
    let mut over = Vec::new();
    for (entity, emitter) in world.all::<Emitter>() {
        if emitter.remove_at.is_some_and(|end| tick >= end) {
            over.push(entity);
        }
    }
    for entity in over {
        world.despawn(entity);
    }
}

/// The component of this crate.
pub fn types(types: &mut Types) {
    types.add::<Emitter>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_reflect::{find, write};

    #[test]
    fn agents_can_start_and_change_an_effect() {
        let mut all = Types::new();
        types(&mut all);
        let mut world = World::with_types(all);
        world.spawn("torch");
        write(&mut world, "torch/emitter", "{\"effect\": \"fire\"}").unwrap();
        write(&mut world, "torch/emitter/on", "false").unwrap();
        assert_eq!(find(&world, "torch/emitter/effect").unwrap()[0].1, "fire");
        let fault = write(&mut world, "torch/emitter/speeed", "2").unwrap_err().to_string();
        assert!(fault.contains("did you mean `speed`"), "{fault}");
    }
    #[test]
    fn what_is_played_goes_by_itself() {
        let mut world = World::new();
        let (a, b) = (play(&mut world, "explosion", Vec3::ZERO, 10), play(&mut world, "explosion", Vec3::ZERO, 10));
        assert_ne!(world.get::<Emitter>(a).unwrap().seed, world.get::<Emitter>(b).unwrap().seed);
        sweep(&mut world, 609);
        assert_eq!(world.len(), 2);
        sweep(&mut world, 610);
        assert!(world.is_empty());
    }
    #[test]
    fn forgotten_bursts_still_count() {
        let mut emitter = Emitter::new("sparks", 0);
        (0..40).for_each(|tick| emitter.burst(tick, 3));
        assert_eq!((emitter.bursts.len(), emitter.bursts[15].before), (REMEMBERED, 39 * 3));
    }
}
