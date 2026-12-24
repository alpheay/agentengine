//! What the physics in space needs from files and from what is drawn, and what figures need from it.
use super::{Solid, Turns};
use crate::library::Library;
use crate::look::Mesh;
use crate::physics::{Body, BodyKind, Character, Collider, Physics, Shape};
use agentengine_animation::{Animator, Attached, Parameter};
use agentengine_core::math::real;
use agentengine_core::{Quat, Tick, Transform3D, Vec3};
use agentengine_world::{Entity, Transform, World};
use std::collections::BTreeSet;

/// Give everything the collider that it asks for with `solid`. A character with a figure gets one that begins at its
/// feet, because that is where a figure begins.
pub fn fit(world: &mut World) {
    let mut news = Vec::new();
    for (entity, _) in world.all::<Solid>() {
        let Some(mesh) = world.get::<Mesh>(entity) else { continue };
        let wanted = shape_of(mesh, world.has::<Body>(entity));
        let known = world.get::<Collider>(entity);
        if known.is_none_or(|known| known.shape != wanted) {
            news.push((entity, Collider { shape: wanted, ..known.cloned().unwrap_or_default() }));
        }
    }
    for (entity, _) in world.all::<Character>() {
        if world.has::<Animator>(entity) && !world.has::<Collider>(entity) {
            news.push((entity, Collider { offset: Vec3::UP * 0.9, ..Collider::capsule(0.3, 1.8) }));
        }
    }
    for (entity, collider) in news {
        world.insert(entity, collider);
    }
}

fn shape_of(mesh: &Mesh, moves: bool) -> Shape {
    match mesh {
        Mesh::Box { size } | Mesh::RoundedBox { size, .. } => Shape::Box { size: *size },
        Mesh::Ball { radius } => Shape::Ball { radius: *radius },
        Mesh::Capsule { radius, height } => Shape::Capsule { radius: *radius, height: *height },
        Mesh::Cylinder { radius, height } => Shape::Cylinder { radius: *radius, height: *height },
        Mesh::Cone { radius, height } => Shape::Cone { radius: *radius, height: *height },
        Mesh::Torus { radius, thickness } => Shape::Cylinder { radius: radius + thickness, height: thickness * 2. },
        Mesh::Plane { size } => {
            let (x, z) = (size.x / 2., size.y / 2.);
            let points = [[-x, -z], [-x, z], [x, z], [x, -z]].map(|[x, z]| Vec3::new(x, 0., z)).into();
            Shape::Mesh { points, triangles: vec![[0, 1, 2], [0, 2, 3]] }
        }
        Mesh::Wedge { size } => {
            let h = *size * 0.5;
            let points =
                [[-1., -1., 1.], [1., -1., 1.], [-1., -1., -1.], [1., -1., -1.], [-1., 1., -1.], [1., 1., -1.]];
            Shape::Hull { points: points.map(|[x, y, z]: [f32; 3]| Vec3::new(x * h.x, y * h.y, z * h.z)).into() }
        }
        Mesh::Model { file, part } => {
            let name = if part.is_empty() { file.clone() } else { format!("{file}#{part}") };
            Shape::Model { name, hull: moves }
        }
    }
}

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

/// Of a file, or of one part of it: `rocks.glb#large`. A part lies where the entity is, as when it is drawn.
fn triangles(name: &str, library: &Library) -> Option<(Vec<Vec3>, Vec<[u32; 3]>)> {
    let (file, part) = name.split_once('#').unwrap_or((name, ""));
    let model = library.model(file)?;
    let (mut points, mut triangles) = (Vec::new(), Vec::new());
    let mut places: Vec<(Transform3D, bool)> = Vec::with_capacity(model.nodes.len());
    for node in &model.nodes {
        let above = node.parent.and_then(|parent| places.get(parent as usize).copied());
        let named = !part.is_empty() && node.name == part;
        let place = match above {
            _ if named => Transform3D::IDENTITY,
            Some((above, _)) => above * node.transform,
            None => node.transform,
        };
        let shown = named || part.is_empty() || above.is_some_and(|(_, shown)| shown);
        places.push((place, shown));
        let mesh = node.mesh.filter(|_| shown && node.visible).and_then(|index| model.meshes.get(index as usize));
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

/// What hangs on a bone goes where the bone goes, so its body must not fall faster and faster meanwhile. Let go, it
/// falls from rest.
pub fn hold(world: &mut World) {
    for entity in world.having::<(&Attached, &Body)>() {
        if let Some(body) = world.get_mut::<Body>(entity)
            && body.kind == BodyKind::Dynamic
        {
            (body.velocity, body.spin) = (Vec3::ZERO, Vec3::ZERO);
        }
    }
}
