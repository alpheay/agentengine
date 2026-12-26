#![doc = include_str!("../README.md")]
mod animator;
mod attach;
mod body;
mod clip;
mod condition;
mod describe;
mod feet;
mod graph;
mod ik;
mod library;
mod machine;
mod overlay;
mod poses;
mod retarget;
mod review;
mod rig;
mod skeleton;
mod space;
mod value;

pub use animator::{Animator, Goal, GoalKind, Grip, Playing, Track};
pub use attach::{Attached, Spans, attach_to_bone};
pub use body::{Build, Sway};
pub use clip::{Clip, Event};
pub use describe::describe;
pub use feet::{Feet, Floor, Footing, Sole, footing, plant_feet, plant_feet_on};
pub use graph::{ClipRules, FADE, Figure, Graph, Layer, Root, State, Transition};
pub use library::{Library, Movement, animate, events, play};
pub use overlay::{Overlay, overlay};
pub use poses::Poses;
pub use review::{Finding, Picture, Remedy, Review, review, solid};
pub use rig::{Rig, Shown};
pub use skeleton::{Bone, Local, Mask, Pose, Skeleton};
pub use value::{Amount, Beginning, Names, Parameter, Spot, Times};

use agentengine_assets::{Model, read_gltf};
use agentengine_world::Types;
use std::sync::LazyLock;

/// The file of the figure that comes with the engine: a person of 1.8 m with the clips `idle`, `walk`, `run`,
/// `jump`, `fall` and `wave`.
pub const MANNEQUIN: &[u8] = include_bytes!("../assets/mannequin.glb");

/// The figure that comes with the engine.
pub fn mannequin() -> &'static Model {
    static MODEL: LazyLock<Model> =
        LazyLock::new(|| read_gltf("mannequin.glb", MANNEQUIN, |_| None).map(|gltf| gltf.model).unwrap_or_default());
    &MODEL
}

/// Everything here that an entity can carry. A game adds it to the types of its world.
pub fn types(types: &mut Types) {
    types.add::<Animator>().add::<Feet>().add::<Attached>().offer::<Spans>().offer::<Build>();
}

#[cfg(doctest)]
#[doc = include_str!("../Moving.md")]
struct Moving;
