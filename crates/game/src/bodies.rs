//! What the physics needs from the files of a game, and what figures and tile maps need from the physics.
#[cfg(feature = "physics-flat")]
mod flat;
#[cfg(feature = "physics")]
mod space;

#[cfg(feature = "physics-flat")]
pub use flat::fit2;
#[cfg(feature = "physics")]
pub use space::{fit, give_models, hold, step, tell, triangles, turn};
#[cfg(feature = "physics")]
use {agentengine_core::Vec3, agentengine_world::Entity};

/// The entity stops others where it can be seen: its collider gets the shape of its [`Mesh`](crate::Mesh), or in a flat
/// world that of its [`Shape2`](crate::sprite::Shape2). `solid = {}` in a scene file. With a `body` too it falls and
/// can be pushed. All else about it stands in `collider` or `collider2`, such as `friction`.
#[derive(Clone, Debug, Default, PartialEq, agentengine_reflect::Reflect, agentengine_reflect::Component)]
#[reflect(default)]
pub struct Solid {}

/// Turns the entity to where its [`Character`](crate::physics::Character) walks, or that of its parent:
/// `turns = {}` in a scene file. A figure looks forward, to -Z.
///
/// `turns = { at = "camera", ease = 0.2 }` looks where the camera looks and walks sideways and backwards, as in a game
/// where one aims, and `turns = { at = { entity = "wolf" } }` circles around somebody. A graph with `ahead` and `side`
/// has the steps for it, see `describe graphs`.
#[cfg(feature = "physics")]
#[derive(Clone, Debug, PartialEq, agentengine_reflect::Reflect, agentengine_reflect::Component)]
#[reflect(default)]
pub struct Turns {
    /// In degrees per second.
    #[reflect(min = 0)]
    pub speed: f32,
    #[reflect(added)]
    pub at: Toward,
    /// Seconds in which a turn begins and ends softly. 0 turns with full speed until it is there.
    #[reflect(added, min = 0)]
    pub ease: f32,
    /// Degrees per second to the left at the moment. Set by the physics if there is an `ease`.
    #[reflect(added, live)]
    pub now: f32,
}

#[cfg(feature = "physics")]
impl Default for Turns {
    fn default() -> Self {
        Self { speed: 720., at: Toward::Walk, ease: 0., now: 0. }
    }
}

/// Where somebody who [`Turns`] looks.
#[cfg(feature = "physics")]
#[derive(Clone, Copy, Debug, Default, PartialEq, agentengine_reflect::Reflect)]
pub enum Toward {
    /// Where it walks.
    #[default]
    Walk,
    /// Where the camera looks that makes the picture.
    Camera,
    /// At somebody, wherever they go.
    Entity(Entity),
    Point(Vec3),
}

#[cfg(feature = "physics")]
impl From<Entity> for Toward {
    fn from(entity: Entity) -> Self {
        Self::Entity(entity)
    }
}
#[cfg(feature = "physics")]
impl From<Vec3> for Toward {
    fn from(point: Vec3) -> Self {
        Self::Point(point)
    }
}
