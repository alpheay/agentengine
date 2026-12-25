//! What the physics has to do with walkers: who moves them, and what else moves around.
#[cfg(feature = "physics-flat")]
use agentengine_core::Vec3;
use agentengine_nav::{Obstacle, Passing, Walker};
use agentengine_world::{Entity, World};

/// Whether an entity belongs to a walker or to something that is told to be an [`Obstacle`]: never to the ground.
pub(super) fn goes(world: &World, entity: Entity) -> bool {
    // Not only the topmost one: a level can hold its walkers.
    let mut above = std::iter::successors(Some(entity), |entity| world.parent(*entity));
    above.any(|entity| world.has::<Walker>(entity) || world.has::<Obstacle>(entity))
}

fn top(world: &World, mut entity: Entity) -> Entity {
    while let Some(above) = world.parent(entity) {
        entity = above;
    }
    entity
}

/// Up to which speed something is in the way. Nobody can step aside for a bullet.
fn fastest(world: &World) -> Option<f32> {
    world.all::<Walker>().map(|(_, walker)| walker.speed * 4.).reduce(f32::max)
}

/// The bodies and characters that walkers have to go around.
#[cfg(feature = "physics")]
pub(crate) fn passing(world: &World, physics: &crate::physics::Physics) -> Vec<Passing> {
    let Some(fastest) = fastest(world) else { return Vec::new() };
    let post = |post: crate::physics::Post| Passing {
        entity: top(world, post.entity),
        at: post.at,
        radius: post.radius,
        // Who stands on top of it is not beside it.
        height: post.height * 0.95,
        velocity: post.velocity,
    };
    // Asked before `top`: that can be a level, which goes nowhere.
    physics.moving(fastest).into_iter().filter(|post| !goes(world, post.entity)).map(post).collect()
}

/// The same in a flat world.
#[cfg(feature = "physics-flat")]
pub(crate) fn passing2(world: &World) -> Vec<Passing> {
    let Some(fastest) = fastest(world) else { return Vec::new() };
    let post = |post: crate::physics::Post2| Passing {
        entity: top(world, post.entity),
        at: Vec3::new(post.at.x, post.at.y, 0.),
        radius: post.radius,
        height: 1.,
        velocity: Vec3::new(post.velocity.x, post.velocity.y, 0.),
    };
    let all = crate::physics::moving2(world, fastest).into_iter();
    all.filter(|post| !goes(world, post.entity)).map(post).collect()
}

/// Those that a character moves are not moved by the walker. `lift` gives how far their feet are below them.
pub(crate) fn prepare(world: &mut World, lift: impl Fn(&World, Entity) -> Option<f32>) {
    let mut news = Vec::new();
    for (entity, walker) in world.all::<Walker>() {
        if let Some(lift) = lift(world, entity)
            && (walker.moves || walker.lift != lift)
        {
            news.push((entity, lift));
        }
    }
    for (entity, lift) in news {
        if let Some(walker) = world.get_mut::<Walker>(entity) {
            (walker.moves, walker.lift) = (false, lift);
        }
    }
}
