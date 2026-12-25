//! What the physics in space needs from files and from what is drawn, and what figures need from it.
use super::{Solid, Toward, Turns};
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
    crate::ground::give(world, physics, library);
    let mut done = BTreeSet::new();
    for (_, collider) in world.all::<Collider>() {
        let Shape::Model { name, .. } = &collider.shape else { continue };
        if crate::ground::is_land(name) {
            continue;
        }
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
pub fn triangles(name: &str, library: &Library) -> Option<(Vec<Vec3>, Vec<[u32; 3]>)> {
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

/// Let one step pass. A figure in a state with `walk = 0` stands meanwhile, one that is down lies, and one that stands
/// frozen after a hit goes on afterwards as if nothing had been, with the push of the blow.
pub fn step(world: &mut World, physics: &mut Physics, figures: &agentengine_animation::Library) {
    let mut before = Vec::new();
    for (entity, animator) in world.all::<Animator>() {
        let part = figures.walk(animator);
        if part >= 1. {
            continue;
        }
        let entity = if world.has::<Character>(entity) { Some(entity) } else { world.parent(entity) };
        if let Some((entity, character)) = entity.and_then(|entity| Some((entity, world.get::<Character>(entity)?))) {
            before.push((entity, character.clone(), part, animator.paused > 0));
        }
    }
    for (entity, _, part, frozen) in &before {
        let Some(character) = world.get_mut::<Character>(*entity) else { continue };
        character.walk *= *part;
        if *part == 0. {
            character.jump = 0.;
        }
        if *frozen {
            (character.velocity, character.gravity_scale) = (Vec3::ZERO, 0.);
        }
    }
    physics.step(world);
    for (entity, character, _, frozen) in before {
        match world.get_mut::<Character>(entity) {
            Some(now) if frozen => *now = character,
            Some(now) => now.walk = character.walk,
            None => {}
        }
    }
}

/// Where the camera looks that makes the picture.
fn view(world: &World) -> Option<Vec3> {
    let (camera, _) = crate::rig::front(world)?;
    Some(world.global(camera).basis * Vec3::FORWARD)
}

/// From the eyes of a figure to the middle of what it looks at, if it does not look where it walks.
fn sight(world: &World, entity: Entity, turns: &Turns) -> Option<Vec3> {
    let middle = |entity: Entity| {
        let collider = world.get::<Collider>(entity).or_else(|| world.get(world.parent(entity)?));
        world.global(entity).origin + collider.map_or(Vec3::ZERO, |collider| collider.offset)
    };
    let target = match turns.at {
        Toward::Walk => return None,
        Toward::Camera => return view(world),
        Toward::Entity(other) => world.contains(other).then(|| middle(other))?,
        Toward::Point(point) => point,
    };
    Some(target - middle(entity))
}

/// To the left of -Z, in radians.
fn yaw(way: Vec3) -> f64 {
    real::atan2(-way.x(), -way.z())
}
fn around(angle: f64) -> f64 {
    (angle + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

/// Of a shape that stands upright.
fn height(shape: &Shape) -> Option<f64> {
    match shape {
        Shape::Box { size } => Some(size.y()),
        Shape::Ball { radius } => Some(f64::from(*radius) * 2.),
        Shape::Capsule { height, .. } | Shape::Cylinder { height, .. } | Shape::Cone { height, .. } => {
            Some((*height).into())
        }
        _ => None,
    }
}

/// Tell the graphs of figures how they move, if they want to know: `speed` and `grounded` by their names, and the
/// rest of [`TOLD`](crate::figures::TOLD) if the graph says `"told"`.
pub fn tell(world: &mut World, figures: &agentengine_animation::Library) {
    if world.first::<Character>().is_none() {
        return;
    }
    let mut news: Vec<(Entity, &str, Parameter)> = Vec::new();
    let mut kept = Vec::new();
    for (entity, animator) in world.all::<Animator>() {
        let Some(character) = walks(world, entity) else { continue };
        let Some(graph) = figures.graph(&animator.graph) else { continue };
        let up = character.up;
        let along = character.velocity - up * character.velocity.dot(up);
        let mut tell = |name, value: Parameter| {
            if animator.parameters.get(name) != Some(&value) {
                news.push((entity, name, value));
            }
        };
        if graph.parameters.contains_key("speed") {
            tell("speed", along.length().into());
        }
        if graph.parameters.contains_key("grounded") {
            tell("grounded", (character.on_ground || character.gravity_scale == 0.).into());
        }
        let told: Vec<&str> = graph.told().collect();
        if told.is_empty() {
            continue;
        }
        let asks = |name: &str| told.contains(&name);
        let looks = world.global(entity).basis;
        let front = (looks * Vec3::FORWARD).normalized();
        for (name, way) in [("ahead", front), ("side", (looks * Vec3::RIGHT).normalized()), ("rising", up)] {
            if asks(name) {
                tell(name, if name == "rising" { character.velocity } else { along }.dot(way).into());
            }
        }
        if asks("turning") {
            let heading = yaw(front);
            let turned = around(heading - animator.heading.unwrap_or(heading));
            tell("turning", (-turned.to_degrees() / Tick::DT).into());
            kept.push((entity, Some(heading), None));
        }
        if asks("crouched") {
            let collider = world.get::<Collider>(entity).or_else(|| world.get(world.parent(entity)?));
            let now = collider.and_then(|collider| height(&collider.shape)).unwrap_or(0.);
            let tallest = animator.tallest.unwrap_or(0.).max(now);
            tell("crouched", (now < tallest * 0.85).into());
            kept.push((entity, None, Some(tallest)));
        }
        if asks("aim") {
            let turns = world.get::<Turns>(entity).or_else(|| world.get(world.parent(entity)?));
            let way = turns.and_then(|turns| sight(world, entity, turns)).unwrap_or(front);
            let high = way.dot(up);
            tell("aim", real::atan2(high, (way - up * high).length()).to_degrees().into());
        }
    }
    for (entity, name, value) in news {
        if let Some(animator) = world.get_mut::<Animator>(entity) {
            animator.set(name, value);
        }
    }
    for (entity, heading, tallest) in kept {
        if let Some(animator) = world.get_mut::<Animator>(entity) {
            animator.heading = heading.or(animator.heading);
            animator.tallest = tallest.or(animator.tallest);
        }
    }
}

pub fn turn(world: &mut World, figures: &agentengine_animation::Library) {
    let mut news = Vec::new();
    for (entity, turns) in world.all::<Turns>() {
        let Some(place) = world.get::<Transform>(entity) else { continue };
        let figure = world.get::<Animator>(entity);
        // Neither the dead nor the frozen turn, and in the middle of a blow nobody turns to where he wants to walk.
        if figure.is_some_and(|figure| figure.down || figure.paused > 0) {
            continue;
        }
        let (to, free) = match turns.at {
            Toward::Walk => {
                let Some(character) = walks(world, entity) else { continue };
                (character.walk, figure.map_or(1., |figure| figures.walk(figure)))
            }
            _ => {
                let Some(way) = sight(world, entity, turns) else { continue };
                let above = world.parent(entity).map(|parent| world.global(parent).basis);
                (above.map_or(way, |above| above.inverse() * way), 1.)
            }
        };
        // Somebody who hardly moves goes on looking where he was looking.
        let stands = real::hypot(to.x.into(), to.z.into()) < 0.05;
        if stands && turns.now == 0. {
            continue;
        }
        let wanted = if stands {
            0.
        } else {
            let forward = place.rotation * Vec3::FORWARD;
            let wanted = real::atan2(-to.x(), -to.z()) - real::atan2(-forward.x(), -forward.z());
            around(wanted)
        };
        let most = f64::from(turns.speed).to_radians() * Tick::DT * free;
        let (angle, now) = if turns.ease > 0. {
            // A spring that does not swing: it is there after about `ease` seconds. It has full speed after a half of
            // them at the earliest.
            let pull = (5. / f64::from(turns.ease)).min(0.5 / Tick::DT);
            let before = f64::from(turns.now).to_radians();
            let push = pull * pull * wanted - 2. * pull * before;
            let next = before + push * Tick::DT;
            let gained = if next * before > 0. { before.abs() } else { 0. };
            let limit = gained + f64::from(turns.speed).to_radians() * 2. / f64::from(turns.ease) * Tick::DT;
            let angle = (next.clamp(-limit, limit) * Tick::DT).clamp(-most, most);
            let rests = angle.abs() < 1e-5 && wanted.abs() < 1e-3;
            (angle, if rests { 0. } else { (angle / Tick::DT).to_degrees() as f32 })
        } else {
            (wanted.clamp(-most, most), 0.)
        };
        if angle.abs() > 1e-4 || now != turns.now {
            news.push((entity, (Quat::from_axis_angle(Vec3::UP, angle) * place.rotation).normalized(), now));
        }
    }
    for (entity, rotation, now) in news {
        if let Some(place) = world.get_mut::<Transform>(entity) {
            place.rotation = rotation;
        }
        if let Some(turns) = world.get_mut::<Turns>(entity).filter(|turns| turns.now != now) {
            turns.now = now;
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
