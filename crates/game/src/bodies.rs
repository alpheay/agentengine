//! What the physics needs from the files of a game, and what figures and tile maps need from the physics.
#[cfg(feature = "physics-flat")]
mod flat;
#[cfg(feature = "physics")]
mod space;

#[cfg(feature = "physics-flat")]
pub use flat::fit2;
#[cfg(feature = "physics")]
pub use space::{fit, give_models, hold, tell, turn};

/// The entity stops others where it can be seen: its collider gets the shape of its [`Mesh`](crate::Mesh), or in a flat
/// world that of its [`Shape2`](crate::sprite::Shape2). `solid = {}` in a scene file. With a `body` too it falls and
/// can be pushed. All else about it stands in `collider` or `collider2`, such as `friction`.
#[derive(Clone, Debug, Default, PartialEq, agentengine_reflect::Reflect, agentengine_reflect::Component)]
#[reflect(default)]
pub struct Solid {}

/// Turns the entity to where its [`Character`](crate::physics::Character) walks, or that of its parent:
/// `turns = {}` in a scene file. A figure looks forward, to -Z.
#[cfg(feature = "physics")]
#[derive(Clone, Debug, PartialEq, agentengine_reflect::Reflect, agentengine_reflect::Component)]
#[reflect(default)]
pub struct Turns {
    /// In degrees per second.
    #[reflect(min = 0)]
    pub speed: f32,
}

#[cfg(feature = "physics")]
impl Default for Turns {
    fn default() -> Self {
        Self { speed: 720. }
    }
}
