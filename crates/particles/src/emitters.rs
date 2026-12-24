//! What a picture has to know of a world to show its particles.
use crate::Emitter;
use crate::particles::length;
use agentengine_core::{Transform2D, Vec2};
use agentengine_render::Pose;
use agentengine_world::{Entity, Transform, Transform2, World};

/// What the emitters of a world do at one tick. A program that draws nothing now can keep them for a few ticks and give
/// them to [`Particles::follow_emitters`](crate::Particles::follow_emitters) later. The picture is then the same as if
/// there had been one after every tick. Of a time without a change the first and the last tick are enough.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Emitters(pub(crate) Vec<Emitting>);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Emitting {
    pub entity: Entity,
    pub emitter: Emitter,
    pub pose: Pose,
    pub flat: bool,
}

impl Emitters {
    pub fn of(world: &World) -> Self {
        let one = |(entity, emitter): (Entity, &Emitter)| {
            let emitter = emitter.sane().into_owned();
            let flat = is_flat(world, entity);
            let mut pose: Pose = if flat { flat_place(world, entity) } else { world.global(entity).into() };
            // Numbers that are none, or far too large, must not reach the memory of the card.
            let sane = |v: f64, most: f64| if v.is_finite() { v.clamp(-most, most) } else { 0. };
            pose.axes = pose.axes.map(|axis| axis.map(|v| sane(v * f64::from(emitter.scale), 1e6)));
            pose.origin = pose.origin.map(|v| sane(v, 1e9));
            Emitting { entity, emitter, pose, flat }
        };
        Self(world.all::<Emitter>().map(one).collect())
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// The effects that run, with their entities.
    pub fn effects(&self) -> impl Iterator<Item = (Entity, &str)> {
        self.0.iter().map(|one| (one.entity, one.emitter.effect.as_str()))
    }
    /// Whether some of them are in a flat world.
    pub fn any_flat(&self) -> bool {
        self.0.iter().any(|one| one.flat)
    }
}

/// Whether its particles are in a flat world. A part without a place of its own is where its parent is.
pub fn is_flat(world: &World, entity: Entity) -> bool {
    let mut at = Some(entity);
    while let Some(entity) = at {
        if world.has::<Transform2>(entity) || world.has::<Transform>(entity) {
            return world.has::<Transform2>(entity);
        }
        at = world.parent(entity);
    }
    false
}

fn flat_place(world: &World, entity: Entity) -> Pose {
    let own = |entity| world.get::<Transform2>(entity).map_or(Transform2D::IDENTITY, Transform2::matrix);
    let mut place = own(entity);
    let mut above = world.parent(entity);
    while let Some(parent) = above {
        place = own(parent) * place;
        above = world.parent(parent);
    }
    let axis = |v: Vec2| [f64::from(v.x), f64::from(v.y), 0.];
    let size = (length(axis(place.x)) * length(axis(place.y))).sqrt();
    Pose { axes: [axis(place.x), axis(place.y), [0., 0., size]], origin: axis(place.origin) }
}
