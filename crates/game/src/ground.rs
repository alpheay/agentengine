//! What the state and the files of a game have to do with [`agentengine_land`]: its colliders, its files, its mistakes.
use crate::base::Base;
use crate::library::{self, Library};
use crate::look::Mesh;
use agentengine_assets::Numbers;
use agentengine_core::{Color, Fault, Result, Vec2, Vec3};
use agentengine_land::{Around, DECALS, Decal, Mark, OnGround, Picture, Scatter, Terrain};
use agentengine_reflect::{Reflect, StateHash, Value, closest};
use agentengine_world::{Entity, World};
use std::fmt::Write;
use std::sync::Arc;

/// The files of `step.decal`, below `assets`.
pub const FOLDER: &str = "decals";

/// A picture of heights with a number for its content. Nothing after a fault.
pub type Heights = Option<(Arc<Picture>, u64)>;

impl Around for Library {
    fn picture(&self, file: &str) -> Heights {
        if let Some(known) = self.heights().get(file) {
            return known.clone();
        }
        let made = heights(file, self).map_err(|fault| self.fault(fault)).ok();
        let made = made.map(|picture| {
            let mut hash = StateHash::new();
            picture.values.iter().for_each(|v| hash.float32(*v));
            (Arc::new(picture), hash.finish())
        });
        self.heights().insert(file.to_owned(), made.clone());
        made
    }
    fn top(&self, world: &World, entity: Entity) -> Option<(Vec2, f32)> {
        match world.get::<Mesh>(entity)? {
            Mesh::Plane { size } => Some((*size, 0.)),
            Mesh::Box { size } | Mesh::RoundedBox { size, .. } => Some((Vec2::new(size.x, size.z), size.y / 2.)),
            _ => None,
        }
    }
}

fn heights(file: &str, library: &Library) -> Result<Picture> {
    let (path, numbers) = library.find::<Numbers>(file).map_err(|fault| {
        let is_picture = file.ends_with(".png") && !file.starts_with("heights/");
        if is_picture { fault.fix("a picture of heights has its place in `assets/heights`") } else { fault }
    })?;
    let wrong = |cause: String| Fault::new(cause).at(format!("assets/{path}"), 0);
    let [_, columns] = numbers.shape[..] else {
        return Err(wrong(format!("heights need rows and columns, and this has the shape {:?}", numbers.shape)));
    };
    let values = numbers.floats().ok_or_else(|| wrong("heights have to be 32-bit floats".into()))?;
    if columns < 2 || values.len() < columns * 2 {
        return Err(wrong("heights need at least two rows and two columns".into()));
    }
    Ok(Picture { columns, values })
}

/// Let grow what consists of prefabs, and put what has `on_ground` where the ground is.
pub fn settle(world: &mut World, base: &Base) {
    let library = &base.library;
    if world.first::<Scatter>().is_some() {
        agentengine_land::plant(world, &mut library.land(), library, |world, prefab, place| {
            // `problems` tells about names that do not exist.
            base.scenes.spawn(world, prefab, "", place).ok()
        });
    }
    if world.first::<OnGround>().is_none() {
        return;
    }
    let grounds = library.land().grounds(world, library);
    agentengine_land::stand(world, &grounds, lowest, moves);
}

/// Whether the physics or a walk decides where it goes.
pub fn moves(world: &World, entity: Entity) -> bool {
    goes(world, entity, true)
}
/// The same without what only the code moves, such as a platform.
pub fn falls(world: &World, entity: Entity) -> bool {
    goes(world, entity, false)
}
fn goes(world: &World, entity: Entity, by_code: bool) -> bool {
    #[cfg(feature = "physics")]
    {
        use crate::physics::{Body, BodyKind, Character};
        let goes = |body: &Body| body.kind == BodyKind::Dynamic || by_code && body.kind == BodyKind::Kinematic;
        world.has::<Character>(entity) || world.get::<Body>(entity).is_some_and(goes)
    }
    #[cfg(not(feature = "physics"))]
    {
        let _ = (world, entity, by_code);
        false
    }
}

/// How far the lowest point of an entity is below its position.
fn lowest(world: &World, entity: Entity) -> f32 {
    let scale = world.global(entity).basis.get_scale().y.abs();
    let own = match world.get::<Mesh>(entity) {
        Some(Mesh::Box { size } | Mesh::RoundedBox { size, .. } | Mesh::Wedge { size }) => size.y / 2.,
        Some(Mesh::Ball { radius }) => *radius,
        Some(Mesh::Capsule { height, .. } | Mesh::Cylinder { height, .. } | Mesh::Cone { height, .. }) => height / 2.,
        Some(Mesh::Torus { thickness, .. }) => *thickness,
        // A model stands on its own zero.
        Some(Mesh::Plane { .. } | Mesh::Model { .. }) => 0.,
        None => below(world, entity),
    };
    // A body that begins inside the ground is pushed away.
    own * scale + if moves(world, entity) { 0.02 } else { 0. }
}

#[cfg(feature = "physics")]
fn below(world: &World, entity: Entity) -> f32 {
    use crate::physics::{Character, Collider, Shape};
    let Some(collider) = world.get::<Collider>(entity) else {
        // It gets its capsule later: around its middle, or from its feet on if it has a figure.
        let is_middle = world.has::<Character>(entity) && !world.has::<agentengine_animation::Animator>(entity);
        return if is_middle { 0.9 } else { 0. };
    };
    let half = match &collider.shape {
        Shape::Box { size } => size.y / 2.,
        Shape::Ball { radius } => *radius,
        Shape::Capsule { height, .. } | Shape::Cylinder { height, .. } | Shape::Cone { height, .. } => height / 2.,
        _ => return 0.,
    };
    half - collider.offset.y
}
#[cfg(not(feature = "physics"))]
fn below(_: &World, _: Entity) -> f32 {
    0.
}

#[cfg(feature = "physics")]
pub use solid::{fit, give, is_land};
#[cfg(feature = "physics")]
mod solid {
    use super::*;
    use crate::physics::{Collider, Physics, Shape};
    use agentengine_core::Transform3D;
    use agentengine_land::{Block, FORMS, Grounds, Grown, Store, Thing, block, blocks, wrap};

    const LAND: &str = "land/";
    const THINGS: &str = "scatter/";

    /// Whether the triangles of a shape come from here and not from a file.
    pub fn is_land(name: &str) -> bool {
        name.starts_with(LAND) || name.starts_with(THINGS)
    }
    fn nothing(world: &World) -> bool {
        world.first::<Terrain>().is_none() && world.first::<Scatter>().is_none()
    }

    /// The name of the shape of a scatter. It changes with everything in the state that the shape depends on. When the
    /// file of a model changes, [`give`] brings the new shape under the same name: how often files were read again is
    /// nothing that belongs into the state.
    fn name_of(grown: &Grown<Vec<Thing>>, scatter: &Scatter, seen_from: Transform3D) -> String {
        let mut hash = StateHash::new();
        hash.word(grown.hash);
        let to = seen_from.affine_inverse() * grown.place;
        for v in [to.basis * Vec3::RIGHT, to.basis * Vec3::UP, to.basis * Vec3::new(0., 0., 1.), to.origin] {
            // What is attached to its ground stays the same wherever both go.
            v.to_array().iter().for_each(|v| hash.float32((v * 1024.).round() / 1024.));
        }
        if !scatter.models.is_empty() {
            hash.word(0); // As it always was before anybody edits a file.
        }
        format!("{THINGS}{:016x}", hash.finish())
    }

    /// Give terrains and everything solid that is scattered on them their colliders.
    pub fn fit(world: &mut World, library: &Library) {
        if nothing(world) {
            return;
        }
        let mut wanted: Vec<(Entity, Option<String>)> = Vec::new();
        let mut store = library.land();
        let grounds = store.grounds(world, library);
        for ground in &grounds.0 {
            wanted.push((ground.entity, ground.solid.then(|| format!("{LAND}{:016x}", ground.hash))));
        }
        for (entity, scatter) in world.all::<Scatter>() {
            // `problems` tells about two shapes for one entity.
            if world.has::<Terrain>(entity) || world.has::<crate::Solid>(entity) {
                continue;
            }
            let grown = scatter.is_solid().then(|| store.things(world, entity, &grounds, library)).flatten();
            let grown = grown.filter(|grown| !grown.what.is_empty());
            wanted.push((entity, grown.map(|grown| name_of(&grown, scatter, world.global(entity)))));
        }
        drop(store);
        for (entity, name) in wanted {
            let known = world.get::<Collider>(entity);
            let own = known.and_then(|known| match &known.shape {
                Shape::Model { name, .. } if is_land(name) => Some(name),
                _ => None,
            });
            match name {
                Some(name) if own != Some(&name) => {
                    let shape = Shape::Model { name, hull: false };
                    let collider = Collider { shape, ..known.cloned().unwrap_or_default() };
                    world.insert(entity, collider);
                }
                None if own.is_some() => drop(world.remove::<Collider>(entity)),
                _ => {}
            }
        }
    }

    /// Give the physics the shapes that [`fit`] has named, and take away what nobody needs any more.
    pub fn give(world: &World, physics: &mut Physics, library: &Library) {
        if nothing(world) {
            return;
        }
        let mut names = std::collections::BTreeSet::new();
        let mut land: Option<(std::cell::RefMut<'_, Store>, Grounds)> = None;
        for (entity, collider) in world.all::<Collider>() {
            let Shape::Model { name, .. } = &collider.shape else { continue };
            if !is_land(name) {
                continue;
            }
            names.insert(name.clone());
            let grows = world.get::<Scatter>(entity).is_some_and(|scatter| !scatter.models.is_empty());
            let from_files = grows && name.starts_with(THINGS);
            if physics.has_model(name) && (!from_files || library.gave(name)) {
                continue;
            }
            let (store, grounds) = land.get_or_insert_with(|| {
                let mut store = library.land();
                let grounds = store.grounds(world, library);
                (store, grounds)
            });
            if let Some(ground) = grounds.of(entity).filter(|_| name.starts_with(LAND)) {
                let field = &ground.field;
                physics.add_heights(name, field.size, field.columns + 1, &field.heights);
            } else if let Some(scatter) = world.get::<Scatter>(entity)
                && let Some(grown) = store.things(world, entity, grounds, library)
            {
                let forms: Vec<Block> = if scatter.models.is_empty() {
                    (0..FORMS).map(|nth| block(scatter.plant, nth)).collect()
                } else {
                    let points = |file: &String| crate::bodies::triangles(file, library).map(|(points, _)| points);
                    scatter.models.iter().map(|file| wrap(&points(file).unwrap_or_default())).collect()
                };
                let made = blocks(&grown, &forms, world.global(entity));
                physics.add_model(name, made.points, made.triangles);
                library.give(name);
            }
        }
        physics.keep_models(|name| !is_land(name) || names.contains(name));
    }
}

/// A decal by its name: a file of the game, or one of the engine.
pub fn look(name: &str, library: &Library) -> Result<Decal> {
    let files = library.texts(FOLDER)?;
    if let Some((_, path, text)) = files.iter().find(|(own, ..)| own == name) {
        return library::read(&format!("assets/{path}"), text).map_err(|mut faults| faults.swap_remove(0));
    }
    Decal::named(name).ok_or_else(|| {
        let names = files.iter().map(|(name, ..)| name.as_str()).chain(DECALS);
        Fault::new(format!("there is no decal `{name}`")).fix(closest(name, names))
    })
}
/// One of the engine as the text of a file, to copy and change.
pub fn source(name: &str) -> Option<String> {
    let (own, usual) = (Decal::named(name)?.to_value(), Decal::default().to_value());
    let mut out = String::new();
    for (key, value) in own.as_object()?.iter().filter(|(key, value)| usual[key.as_str()] != **value) {
        let _ = writeln!(out, "{key} = {}", inline(value));
    }
    Some(out)
}
fn inline(value: &Value) -> String {
    match value {
        Value::Object(all) if all.is_empty() => "{}".into(),
        Value::Object(all) => {
            let all: Vec<String> = all.iter().map(|(key, value)| format!("{key} = {}", inline(value))).collect();
            format!("{{ {} }}", all.join(", "))
        }
        Value::Array(all) => format!("[{}]", all.iter().map(inline).collect::<Vec<_>>().join(", ")),
        other => other.to_string(),
    }
}

/// In place of one that does not exist, so that somebody sees where it would be.
pub fn missing() -> Decal {
    let shape = Mark::Cross { width: 0.1 };
    Decal { shape, color: Some(Color::rgb(1., 0., 0.8)), glow: 1., life: 5., fade: 1., ..Decal::default() }
}

/// What is wrong in the files, also of those that nothing shows yet.
pub fn mistakes(library: &Library) -> Vec<Fault> {
    let files = match library.texts(FOLDER) {
        Ok(files) => files,
        Err(fault) => return vec![fault],
    };
    let wrong = |(_, path, text): &(String, String, String)| {
        library::read::<Decal>(&format!("assets/{path}"), text).err().unwrap_or_default()
    };
    files.iter().flat_map(wrong).collect()
}

/// Who begins where a tree stands. Such a one is pressed out of it, in the worst case down through the ground.
pub fn inside(world: &World, library: &Library) -> Vec<Fault> {
    let movers = world.all::<OnGround>().map(|(entity, _)| entity).filter(|entity| moves(world, *entity));
    let movers: Vec<_> = movers.map(|entity| (entity, world.global(entity).origin)).collect();
    let mut faults = Vec::new();
    if movers.is_empty() {
        return faults;
    }
    let mut store = library.land();
    let grounds = store.grounds(world, library);
    for (wood, _) in world.all::<Scatter>().filter(|(_, scatter)| scatter.is_solid()) {
        let Some(grown) = store.things(world, wood, &grounds, library) else { continue };
        for (entity, at) in &movers {
            let within = |thing: &agentengine_land::Thing| {
                let way = grown.place * thing.at - *at;
                way.x.hypot(way.z) < 0.5 * thing.size && way.y.abs() < 2.
            };
            if grown.what.iter().any(within) {
                let (name, wood) = (world.label(*entity), world.label(wood));
                let fault = Fault::new(format!("`{name}` begins inside something that `{wood}` has scattered"));
                faults.push(fault.fix("put an entity with `clearing = { radius = 3 }` there, or move it"));
            }
        }
    }
    faults
}

/// An eye that somebody has put into the ground sees nothing but its back.
pub fn below_ground(world: &World, eye: Vec3, library: &Library) -> Option<Fault> {
    world.first::<Terrain>()?;
    let ground = library.land().grounds(world, library).at(eye).filter(|ground| ground.at.y > eye.y)?;
    let (name, height) = (world.label(ground.entity), ground.at.y);
    let cause =
        format!("the eye is below the ground of `{name}`, which has a height of {height:.1} at {}, {}", eye.x, eye.z);
    Some(Fault::new(cause).fix("put it higher, or look near an entity with its name as the view"))
}

/// What the entities ask for and cannot have.
pub fn problems(world: &World, base: &Base) -> Vec<Fault> {
    let library = &base.library;
    let has_land = world.first::<Terrain>().is_some() || world.first::<Scatter>().is_some();
    let mut faults = Vec::new();
    if has_land || world.first::<agentengine_land::Grass>().is_some() {
        faults = library.land().problems(world, library);
    }
    for (entity, scatter) in world.all::<Scatter>() {
        #[cfg(feature = "physics")]
        if scatter.is_solid() && (world.has::<Terrain>(entity) || world.has::<crate::Solid>(entity)) {
            let label = world.label(entity);
            let cause = format!("`{label}` is solid itself, so what is scattered on it cannot be solid too");
            let fix = "give the `scatter` an entity of its own with the other as `parent`, or write `solid = false`";
            faults.push(Fault::new(cause).fix(fix));
        }
        for prefab in &scatter.prefabs {
            if !base.scenes.prefabs().any(|name| name == prefab) {
                let cause = format!("`{}` scatters the prefab `{prefab}`, which does not exist", world.label(entity));
                faults.push(Fault::new(cause).fix(closest(prefab, base.scenes.prefabs())));
            }
        }
    }
    for (entity, _) in world.all::<agentengine_land::Clearing>().filter(|(entity, _)| moves(world, *entity)) {
        let cause =
            format!("`{}` moves with a `clearing`, so everything would grow again with each step", world.label(entity));
        faults.push(Fault::new(cause).fix("give the clearing an entity of its own that stands still"));
    }
    faults.extend(inside(world, library));
    if world.first::<OnGround>().is_some() {
        let grounds = library.land().grounds(world, library);
        for (entity, _) in world.all::<OnGround>() {
            if !world.has::<agentengine_world::Transform>(entity) {
                let cause = format!("`{}` is `on_ground`, but it has no place", world.label(entity));
                faults.push(Fault::new(cause).fix("write `at = [0, 0, 0]` with its x and z beside it"));
            } else if grounds.at(world.global(entity).origin).is_none() {
                let cause =
                    format!("`{}` is `on_ground`, and there is no terrain above or below it", world.label(entity));
                faults.push(Fault::new(cause).fix("move it over a `terrain`, or leave `on_ground` out"));
            }
        }
    }
    faults
}
