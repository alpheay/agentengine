//! Things that a figure carries.
use crate::library::Library;
use crate::space;
use agentengine_core::{Fault, Quat, Result, Vec3};
use agentengine_reflect::{Component, Reflect};
use agentengine_world::{Entity, Transform, World};

/// Keeps a child of a figure at one of its bones, such as a sword in the hand. [`crate::animate`] writes the
/// [`Transform`] of the child in each step.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Attached {
    pub bone: String,
    /// In the space of the bone.
    pub position: Vec3,
    pub rotation: Quat,
}

impl Default for Attached {
    fn default() -> Self {
        Self { bone: String::new(), position: Vec3::ZERO, rotation: Quat::IDENTITY }
    }
}

/// Put an entity into the hand of a figure, or onto another bone:
/// `attach_to_bone(&mut world, sword, player, "hand.r")?`. It becomes a child of the figure.
pub fn attach_to_bone(world: &mut World, thing: Entity, figure: Entity, bone: &str) -> Result<()> {
    if !world.has::<crate::Animator>(figure) {
        let cause = format!("`{}` has no animator", world.label(figure));
        return Err(Fault::new(cause).fix("insert `Animator::new(model)` first"));
    }
    world.attach(thing, Some(figure))?;
    if !world.has::<Transform>(thing) {
        world.insert(thing, Transform::default());
    }
    world.insert(thing, Attached { bone: bone.into(), ..Attached::default() });
    Ok(())
}

/// Move everything that is attached to where its bone is now.
pub(crate) fn follow(world: &mut World, library: &Library) {
    let mut poses = std::collections::BTreeMap::new();
    for thing in world.having::<&Attached>() {
        let Some(figure) = world.parent(thing) else { continue };
        let Some(skeleton) = world.get::<crate::Animator>(figure).and_then(|a| library.rig(&a.model)) else { continue };
        let skeleton = &skeleton.skeleton;
        let Some(attached) = world.get::<Attached>(thing) else { continue };
        let pose = poses.entry(figure).or_insert_with(|| library.pose(world, figure));
        let (Some(pose), Some(bone)) = (pose, skeleton.find(&attached.bone)) else { continue };
        let heading = pose.heading(skeleton, Some(bone));
        let position = pose.position(skeleton, bone) + space::turn(heading, attached.position);
        let rotation = space::unit(heading * attached.rotation);
        match world.get_mut::<Transform>(thing) {
            Some(transform) => (transform.position, transform.rotation) = (position, rotation),
            // One from a scene file that does not say a place, since the bone gives it.
            None => drop(world.insert(thing, Transform { position, rotation, ..Transform::default() })),
        }
    }
}
