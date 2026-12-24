//! Walkers from a scene file: the ground that they can walk on is made of whatever stands still.
use agentengine_core::Vec3;
use agentengine_reflect::{Component, Reflect};

mod flat;
#[cfg(any(feature = "physics", feature = "physics-flat"))]
mod others;
#[cfg(feature = "physics")]
mod space;

pub use flat::Navigation2;
#[cfg(any(feature = "physics", feature = "physics-flat"))]
pub(crate) use others::prepare;
#[cfg(feature = "physics")]
pub use space::Navigation;
#[cfg(feature = "physics-flat")]
pub(crate) use {flat::lead2, others::passing2};
#[cfg(feature = "physics")]
pub(crate) use {
    others::passing,
    space::{feet, lead},
};

/// How many ticks pass until a change of the scenery is seen. Not each: to compare a large level takes a while.
const OFTEN: u64 = 15;

/// A way for walkers that is not on the ground, from its entity to another place: a ladder, a jump, a door, a
/// teleporter. In files `link`, for worlds in space:
///
/// ```toml
/// [entities.ladder]
/// at = [4, 0, 2]
/// link = { to = [0, 3, -1], area = "ladder", cost = 6 }
/// ```
///
/// A walker on it goes straight to the other end, and its state is `Link` with the name of this entity. Both ends have to
/// be on the ground, or not more than a step away.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "link")]
pub struct WalkLink {
    /// The other end, seen from the entity: `[0, 3, -1]` is 3 metres higher and 1 metre ahead. It turns with the entity.
    pub to: Vec3,
    pub both_ways: bool,
    /// What kind it is. Walkers can avoid a kind: `walker.costs = { ladder = "inf" }`.
    pub area: String,
    /// As much as walking so many metres. Without it, its length.
    #[reflect(min = 0)]
    pub cost: Option<f32>,
    /// Nobody takes one that is not open.
    pub open: bool,
    /// Walkers stop in front of it until the game calls `Walker::cross`.
    pub wait: bool,
}

impl Default for WalkLink {
    fn default() -> Self {
        let link = agentengine_nav::Link::default();
        Self { to: Vec3::FORWARD, both_ways: true, area: link.area, cost: None, open: true, wait: false }
    }
}

/// A part of the ground that costs walkers more or less than the rest: mud, a road, a place that nobody may enter. In
/// files `area`:
///
/// ```toml
/// [entities.swamp]
/// at = [4, 0, 2]
/// area = { size = [6, 2, 3], name = "mud", cost = 5 }
/// ```
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "area")]
pub struct WalkArea {
    /// The box around the entity, along the axes of the world. The ground has to be inside. A flat world has no Z.
    pub size: Vec3,
    /// What kind it is. Walkers can have a cost of their own for it: `walker.costs = { mud = 1 }`. Without it, the name of
    /// the entity.
    pub name: String,
    /// What a metre costs. Ordinary ground costs 1, a road 0.5, and `inf` keeps everybody out. Without it the
    /// [`NavSettings`](agentengine_nav::NavSettings) decide, or it is 1.
    #[reflect(min = 0)]
    pub cost: Option<f32>,
}

impl Default for WalkArea {
    fn default() -> Self {
        Self { size: Vec3::splat(2.), name: String::new(), cost: None }
    }
}
