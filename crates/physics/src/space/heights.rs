//! Ground from heights that belongs to no component: a large terrain would make every look at its collider slow.
use super::Physics;
use super::dim::*;
use crate::common::{Model, Refusal, refuse};
use agentengine_core::{Basis, Transform3D, Vec2, Vec3};
use agentengine_world::Entity;
use rapier::parry::shape::HeightFieldFlags;
use rapier::parry::utils::Array2;

/// In place of a corner that a triangle cannot have, so that saves keep their form.
const HEIGHTS: u32 = u32::MAX;

/// Ground from heights in the world, as [`Physics::add_heights`] takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Heights {
    pub place: Transform3D,
    /// Along x and z.
    pub size: Vec2,
    pub columns: u32,
    pub heights: Vec<f32>,
}

impl Physics {
    /// The same as [`add_model`](Self::add_model) for ground from heights: rows from north to south with `columns`
    /// heights each, over `size` metres along x and z around the entity.
    pub fn add_heights(&mut self, name: &str, size: Vec2, columns: u32, heights: &[f32]) {
        let rows = heights.len() as u32 / columns.max(1);
        let mut points = vec![Vec3::new(size.x, 0., size.y)];
        points.extend(heights.chunks(3).map(|three| {
            let at = |i: usize| three.get(i).copied().unwrap_or(0.);
            Vec3::new(at(0), at(1), at(2))
        }));
        self.add_model(name, points, vec![[columns, rows, HEIGHTS]]);
    }
    /// The collider of an entity if it is ground from heights. [`surface`](Self::surface) gives the same as triangles.
    pub fn heights(&self, entity: Entity) -> Option<Heights> {
        let solid = self.state.colliders.get(self.link(entity)?.collider.as_ref()?.handle?)?;
        let field = solid.shape().as_heightfield()?;
        let (rows, columns, scale) = (field.nrows() + 1, field.ncols() + 1, field.scale());
        let heights = (0..rows).flat_map(|r| (0..columns).map(move |c| field.heights()[(r, c)] * scale.y)).collect();
        let pose = solid.position();
        let axis = |axis: Vector| outward(pose.rotation * axis);
        let basis = Basis::from_columns(axis(Vector::X), axis(Vector::Y), axis(Vector::Z));
        let place = Transform3D::new(basis, outward(pose.translation));
        Some(Heights { place, size: Vec2::new(scale.x, scale.z), columns: columns as u32, heights })
    }
    /// Forget the models that `keep` does not want. Colliders that name them go on as they are.
    pub fn keep_models(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.state.models.retain(|name, _| keep(name));
    }
}

/// The shape of a model from [`Physics::add_heights`]. Nothing for one with triangles.
pub fn ground(model: &Model<Point>, scale: Vector) -> Option<Result<SharedShape, Refusal>> {
    let [[columns, rows, HEIGHTS]] = model.triangles[..] else { return None };
    let (columns, rows) = (columns as usize, rows as usize);
    let (size, heights) = model.points.split_first()?;
    let heights: Vec<f32> = heights.iter().flat_map(|three| three.to_array()).take(columns * rows).collect();
    if columns < 2 || rows < 2 || heights.len() < columns * rows || !heights.iter().all(|height| height.is_finite()) {
        return Some(refuse("the heights of the ground do not fill it", "check how they are made"));
    }
    // One column after the other.
    let turned = (0..columns).flat_map(|c| (0..rows).map(move |r| (r, c))).map(|(r, c)| heights[r * columns + c]);
    let grid = Array2::new(rows, columns, turned.collect());
    let scale = Vector::new(size.x, 1., size.z) * scale;
    // Nobody stumbles over the edges between its triangles.
    Some(Ok(SharedShape::heightfield_with_flags(grid, scale, HeightFieldFlags::FIX_INTERNAL_EDGES)))
}
