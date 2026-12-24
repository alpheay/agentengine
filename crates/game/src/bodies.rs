//! What the physics needs from the files of a game, and what figures and tile maps need from the physics.
use crate::library::Library;
use agentengine_world::World;

/// Turns the entity to where its [`Character`](crate::physics::Character) walks, or that of its parent:
/// `turns = {}` in a scene file. A figure looks forward, to -Z.
#[cfg(feature = "physics")]
#[derive(Clone, Debug, PartialEq, agentengine_reflect::Reflect, agentengine_reflect::Component)]
#[reflect(default)]
pub struct Turns {
    /// In degrees per second.
    #[reflect(min = 0)]
    pub speed: f32,
}

#[cfg(feature = "physics")]
impl Default for Turns {
    fn default() -> Self {
        Self { speed: 720. }
    }
}

#[cfg(feature = "physics")]
mod space {
    use super::*;
    use crate::physics::{Character, Collider, Physics, Shape};
    use agentengine_animation::{Animator, Parameter};
    use agentengine_core::math::real;
    use agentengine_core::{Quat, Tick, Transform3D, Vec3};
    use agentengine_world::{Entity, Transform};
    use std::collections::BTreeSet;

    /// Give the physics the triangles of all models that colliders name and that it does not have, or that have
    /// changed.
    pub fn give_models(world: &World, physics: &mut Physics, library: &Library) {
        let mut done = BTreeSet::new();
        for (_, collider) in world.all::<Collider>() {
            let Shape::Model { name, .. } = &collider.shape else { continue };
            if (physics.has_model(name) && library.gave(name)) || !done.insert(name) {
                continue;
            }
            // A missing file is told by the library, and the physics tells whose collider it was.
            if let Some((points, triangles)) = triangles(name, library) {
                physics.add_model(name, points, triangles);
            }
            library.give(name);
        }
    }

    fn triangles(file: &str, library: &Library) -> Option<(Vec<Vec3>, Vec<[u32; 3]>)> {
        let model = library.model(file)?;
        let (mut points, mut triangles) = (Vec::new(), Vec::new());
        let mut places: Vec<Transform3D> = Vec::with_capacity(model.nodes.len());
        for node in &model.nodes {
            let above = node.parent.and_then(|parent| places.get(parent as usize));
            let place = above.map_or(node.transform, |above| *above * node.transform);
            places.push(place);
            let mesh = node.mesh.filter(|_| node.visible).and_then(|index| model.meshes.get(index as usize));
            for surface in mesh.into_iter().flat_map(|mesh| &mesh.surfaces) {
                let first = points.len() as u32;
                points.extend(model.points(surface).into_iter().map(|point| place * point));
                let corners = model.corners(surface.first_index, surface.indices);
                // The renderer has them clockwise, everybody else against the clock.
                let turned = corners.as_chunks::<3>().0.iter().map(|[a, b, c]| [first + a, first + c, first + b]);
                triangles.extend(turned);
            }
        }
        Some((points, triangles))
    }

    fn walks(world: &World, entity: Entity) -> Option<&Character> {
        world.get(entity).or_else(|| world.get(world.parent(entity)?))
    }

    /// Tell the graphs of figures how fast they walk and whether they stand, if they want to know.
    pub fn tell(world: &mut World, figures: &agentengine_animation::Library) {
        if world.first::<Character>().is_none() {
            return;
        }
        let mut news = Vec::new();
        for (entity, animator) in world.all::<Animator>() {
            let Some(character) = walks(world, entity) else { continue };
            let Some(graph) = figures.graph(&animator.graph) else { continue };
            let along = character.velocity - character.up * character.velocity.dot(character.up);
            let now = [
                ("speed", Parameter::from(along.length())),
                ("grounded", Parameter::from(character.on_ground || character.gravity_scale == 0.)),
            ];
            for (name, value) in now {
                if graph.parameters.contains_key(name) && animator.parameters.get(name) != Some(&value) {
                    news.push((entity, name, value));
                }
            }
        }
        for (entity, name, value) in news {
            if let Some(animator) = world.get_mut::<Animator>(entity) {
                animator.set(name, value);
            }
        }
    }

    pub fn turn(world: &mut World) {
        let mut news = Vec::new();
        for (entity, turns) in world.all::<Turns>() {
            let (Some(character), Some(place)) = (walks(world, entity), world.get::<Transform>(entity)) else {
                continue;
            };
            let to = character.walk;
            // Somebody who hardly moves goes on looking where he was looking.
            if to.x.hypot(to.z) < 0.05 {
                continue;
            }
            let forward = place.rotation * Vec3::FORWARD;
            let wanted = real::atan2(-to.x(), -to.z()) - real::atan2(-forward.x(), -forward.z());
            let wanted = (wanted + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
            let most = f64::from(turns.speed).to_radians() * Tick::DT;
            let angle = wanted.clamp(-most, most);
            if angle.abs() > 1e-4 {
                news.push((entity, (Quat::from_axis_angle(Vec3::UP, angle) * place.rotation).normalized()));
            }
        }
        for (entity, rotation) in news {
            if let Some(place) = world.get_mut::<Transform>(entity) {
                place.rotation = rotation;
            }
        }
    }
}
#[cfg(feature = "physics")]
pub use space::*;

/// A collider on a tile map has the shape of all tiles with the tag `solid`.
#[cfg(feature = "physics-flat")]
pub fn fit_tiles(world: &mut World, library: &Library) {
    use crate::physics::{Collider2, Piece2, Shape2};
    use agentengine_sprite::Tilemap;
    let mut news = Vec::new();
    for (entity, map) in world.all::<Tilemap>() {
        let Some(collider) = world.get::<Collider2>(entity) else { continue };
        let rects = map.rects(&library.art(), "solid");
        let part = |rect: &agentengine_core::Rect2| Piece2 {
            shape: Shape2::Box { size: rect.size },
            offset: rect.get_center(),
            degrees: 0.,
        };
        let same = match &collider.shape {
            Shape2::Compound { parts } => {
                parts.len() == rects.len() && parts.iter().zip(&rects).all(|(own, rect)| *own == part(rect))
            }
            _ => rects.is_empty(),
        };
        if !same {
            news.push((entity, Shape2::Compound { parts: rects.iter().map(part).collect() }));
        }
    }
    for (entity, shape) in news {
        if let Some(collider) = world.get_mut::<Collider2>(entity) {
            collider.shape = shape;
        }
    }
}
