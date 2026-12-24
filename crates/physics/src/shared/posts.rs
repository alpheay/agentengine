//! What moves, as something that others can go around.
use super::dim::*;
use agentengine_world::Entity;
use rapier::parry::shape::{Shape, TypedShape};

/// A part of a body that moves, as an upright post with a round foot. A long one is a row of several.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Post {
    /// The one with the body.
    pub entity: Entity,
    /// The middle of its lower end. In the plane, its middle.
    pub at: Point,
    pub radius: f32,
    /// 0 in the plane.
    pub height: f32,
    pub velocity: Point,
}

/// More posts than this do not make a long body any smoother.
const MOST: f32 = 8.;

/// Cover a shape. `add` gets the middle of each post, its radius and half of its height.
pub(super) fn posts(shape: &dyn Shape, pose: &Pose, add: &mut dyn FnMut(Vector, f32, f32)) {
    if let TypedShape::Ball(ball) = shape.as_typed_shape() {
        return add(pose.translation, ball.radius, ball.radius);
    }
    let bounds = shape.compute_local_aabb();
    let sides = sides(bounds.half_extents()).map(|side| pose.rotation * side);
    let long = sides.iter().map(|side| level(*side)).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
    let Some(way) = long.and_then(|long| long.try_normalize()) else { return };
    let height = sides.iter().map(|side| (*side - level(*side)).length()).sum();
    let along: f32 = sides.iter().map(|side| side.dot(way).abs()).sum();
    let across: f32 = sides.iter().map(|side| (level(*side) - way * side.dot(way)).length()).sum();
    let radius = across.min(along).max(along / MOST);
    let middle = pose * bounds.center();
    // They overlap by half, so that nobody goes in between.
    let count = ((along - radius) / radius).ceil().max(0.) as i32;
    for i in 0..=count {
        let place = if count == 0 { 0. } else { (i as f32 / count as f32 * 2. - 1.) * (along - radius) };
        add(middle + way * place, radius, height);
    }
}
