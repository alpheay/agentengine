//! A short pause of the whole world, by which a blow is felt.
use agentengine_animation::Animator;
use agentengine_reflect::{Component, Reflect};
use agentengine_world::World;

/// The world stands still. [`Step::freeze`](crate::Step::freeze) makes an entity with it, which goes by itself.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Freeze {
    /// How many are left.
    pub ticks: u32,
}

pub fn begin(world: &mut World, ticks: u32) {
    let known = world.first::<Freeze>().map(|(entity, _)| entity);
    let entity = match known {
        Some(entity) => entity,
        None if ticks == 0 => return,
        None => world.spawn_unnamed(),
    };
    let ticks = ticks.max(left(world));
    world.insert(entity, Freeze { ticks });
}

pub fn left(world: &World) -> u32 {
    world.first::<Freeze>().map_or(0, |(_, freeze)| freeze.ticks)
}

/// At the end of a tick. The figures have not moved in it if they are `still`, so that nothing of what they told
/// before happens a second time.
pub fn pass(world: &mut World, still: bool) {
    let Some((entity, freeze)) = world.first::<Freeze>() else { return };
    let left = freeze.ticks.saturating_sub(1);
    if left == 0 {
        world.despawn(entity);
    } else {
        world.insert(entity, Freeze { ticks: left });
    }
    if still {
        world.each::<&mut Animator>(|_, animator| {
            animator.fired.clear();
            animator.moved = agentengine_core::Vec3::ZERO;
        });
    }
}
