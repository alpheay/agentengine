//! Characters that make themselves lower, and stand up again where there is room.
use super::{Character, Collider, Filter, Physics, Shape};
use agentengine_core::Vec3;
use agentengine_world::{Entity, Transform, World};

/// How far the room above a head may be missing, and how much of the width does not count, in metres. So nobody is kept
/// down by the ground and the walls that they touch.
const SPARE: f32 = 0.03;

/// The height of a shape that stands upright.
fn height(shape: &mut Shape) -> Option<&mut f32> {
    match shape {
        Shape::Box { size } => Some(&mut size.y),
        Shape::Capsule { height, .. } | Shape::Cylinder { height, .. } => Some(height),
        _ => None,
    }
}
/// The same shape, a little narrower.
fn narrow(mut shape: Shape, by: f32) -> Shape {
    match &mut shape {
        Shape::Box { size } => (size.x, size.z) = (size.x - 2. * by, size.z - 2. * by),
        Shape::Capsule { radius, .. } | Shape::Cylinder { radius, .. } => *radius -= by,
        _ => {}
    }
    shape
}

impl Physics {
    /// Give those the height that they want, before the step looks at the colliders.
    pub(super) fn duck(&self, world: &mut World) {
        let mut news: Vec<(Entity, Collider, Option<[f32; 2]>)> = Vec::new();
        for (entity, character) in world.all::<Character>() {
            if character.crouch.is_none() && character.tall.is_none() {
                continue;
            }
            let Some(mut collider) = world.get::<Collider>(entity).cloned() else { continue };
            let least = if let Shape::Capsule { radius, .. } = collider.shape { 2. * radius } else { 0.1 };
            let middle = collider.offset.y;
            let Some(now) = height(&mut collider.shape) else { continue };
            let [tall, usual] = character.tall.unwrap_or([*now, middle]);
            let wanted = character.crouch.map_or(tall, |low| low.max(least).min(tall));
            if wanted == *now || !wanted.is_finite() {
                continue;
            }
            let rises = wanted > *now;
            *now = wanted;
            collider.offset.y = usual - (tall - wanted) * 0.5;
            if !rises || self.has_room(world, entity, &collider) {
                news.push((entity, collider, (wanted < tall).then_some([tall, usual])));
            }
        }
        for (entity, collider, tall) in news {
            world.insert(entity, collider);
            world.get_mut::<Character>(entity).into_iter().for_each(|character| character.tall = tall);
        }
    }

    /// Whether nothing is where this collider would be.
    fn has_room(&self, world: &World, entity: Entity, collider: &Collider) -> bool {
        let spare = SPARE * self.unit;
        let place = world.global(entity);
        // The feet are on the ground, so it begins above them.
        let mut shape = narrow(collider.shape.clone(), spare);
        height(&mut shape).into_iter().for_each(|height| *height -= 2. * spare);
        let (_, rotation, scale) = (place.origin, place.basis.get_rotation_quaternion(), place.basis.get_scale());
        let position = place * (collider.offset + Vec3::UP * f64::from(spare));
        let place = Transform { position, rotation: rotation * collider.rotation, scale };
        let above = self.overlap(&shape, &place, &Filter::on(collider.hits.clone()).without(entity));
        above.iter().all(|other| world.get::<Collider>(*other).is_some_and(|other| other.one_way))
    }
}
