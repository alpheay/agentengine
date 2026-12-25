//! What somebody who reads the state can do without: settings of the engine's components that have their default, and
//! what the engine only remembers for itself. The components of a game are always whole, because nobody but the
//! game knows what a zero in them means.
use crate::game::Game;
use agentengine_core::Result;
use agentengine_reflect::{Kind, LeftOut, Reflect, Shape, Shapes, Value, find, json, outline};
use agentengine_world::{Types, World};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The components of the engine.
struct Known {
    types: Types,
    shapes: Shapes,
    parts: BTreeMap<&'static str, Shape>,
}

fn known() -> &'static Known {
    static KNOWN: OnceLock<Known> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let (mut types, mut shapes) = (Types::default(), Shapes::default());
        crate::look::types(&mut types);
        let parts = types.shapes(&mut shapes);
        Known { types, shapes, parts }
    })
}

/// Whether a component is one of the engine, and not one that the game has made itself.
pub(crate) fn is_known(types: &Types, name: &str) -> bool {
    types.agree(&known().types, name)
}

/// The path of the world in the state. `None` when it is behind a pointer.
pub(crate) fn place(item: &dyn Reflect, world: &World) -> Option<String> {
    let start = std::ptr::from_ref(item).addr();
    let wanted = std::ptr::from_ref(world).addr();
    if !(start..start + size_of_val(item).max(1)).contains(&wanted) {
        return None;
    }
    let mut found = None;
    // A struct can begin with its world, and then both have the same address. So its parts are asked first.
    item.each_part(&mut |part| {
        if found.is_none() {
            found = place(part.item, world).map(|below| join(part.key, &below));
        }
    });
    found.or_else(|| (start == wanted && size_of_val(item) == size_of::<World>()).then(String::new))
}

fn join(at: &str, key: &str) -> String {
    [at, key].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("/")
}

fn keys(path: &str) -> Vec<&str> {
    path.split('/').filter(|key| !key.is_empty()).collect()
}

/// Parts of the state, and what was left out of them.
pub type Brief = (Vec<(String, Value)>, LeftOut);

/// Like `find`, or like `outline` with a depth. A path to a single field has all of its answer.
pub fn brief<G: Game>(game: &G, path: &str, depth: Option<usize>) -> Result<Brief> {
    let mut parts = depth.map_or_else(|| find(game, path), |depth| outline(game, path, depth))?;
    let mut left = LeftOut::default();
    let Some((types, world)) = game.world().and_then(|world| Some((world.types(), place(game, world)?))) else {
        return Ok((parts, left));
    };
    let world = keys(&world);
    for (path, value) in &mut parts {
        let path = keys(path);
        if path.iter().zip(&world).any(|(a, b)| a != b) {
            continue;
        }
        match path.get(world.len()..).unwrap_or_default() {
            [] => {
                let inner = world.get(path.len()..).unwrap_or_default();
                let inner = inner.iter().try_fold(value, |value, key| value.get_mut(*key));
                let entities = inner.and_then(Value::as_object_mut).into_iter().flatten();
                entities.for_each(|(_, value)| entity(types, value, &mut left));
            }
            [_] => entity(types, value, &mut left),
            [_, name] => component(types, name, value, &mut left),
            _ => {}
        }
    }
    left.memory.sort();
    left.memory.dedup();
    Ok((parts, left))
}

fn entity(types: &Types, value: &mut Value, left: &mut LeftOut) {
    let parts = value.as_object_mut().into_iter().flatten();
    parts.for_each(|(name, value)| component(types, name, value, left));
}

fn component(types: &Types, name: &str, value: &mut Value, left: &mut LeftOut) {
    // A game can have a component of its own with the name of one of the engine.
    let shape = known().parts.get(name).filter(|_| types.agree(&known().types, name));
    let Some(shape) = shape else { return };
    let own = known().shapes.shorten(shape, value);
    left.defaults += own.defaults;
    left.memory.extend(own.memory.iter().map(|path| join(name, path)));
}

/// What a tool has to know to tell what matters in the difference of two states:
/// - `world`: the path below which the entities are.
/// - `live`: paths of numbers that move all the time, so that a tiny step of one means nothing. `*` is any key.
/// - `memory`: paths of what no rule of the game reads, such as the contacts of the physics.
pub fn marks<G: Game>(game: &G, types: &Types) -> Value {
    let world = game.world().and_then(|world| place(game, world));
    let mut shapes = Shapes::default();
    let state = G::describe(&mut shapes);
    let mut all = shapes.marked(&state);
    if let Some(world) = &world {
        for (name, shape) in types.shapes(&mut shapes) {
            let own = shapes.marked(&shape);
            let below = |path: &String| join(world, &join("*", &join(name, path)));
            all.live.extend(own.live.iter().map(below));
            all.memory.extend(own.memory.iter().map(below));
        }
    }
    unsaved(game, "", world.as_deref(), &mut all.memory);
    json!({"world": world, "live": all.live, "memory": all.memory})
}

/// So deep in the state something can say that it is not saved.
const DEEP: usize = 3;
/// More parts than this are things of one kind, and not the fields of a type.
const FIELDS: usize = 40;

/// What is not saved cannot lead to anything.
fn unsaved(item: &dyn Reflect, at: &str, world: Option<&str>, out: &mut Vec<String>) {
    let mut count = 0;
    item.each_part(&mut |_| count += 1);
    if item.part_kind() != Kind::Object || count > FIELDS || world == Some(at) {
        return;
    }
    item.each_part(&mut |part| {
        let path = join(at, part.key);
        if !part.saved {
            out.push(path);
        } else if keys(&path).len() < DEEP {
            unsaved(part.item, &path, world, out);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mesh, Start, Step};
    use agentengine_world::Transform;

    /// Has its world where nobody expects it, and first.
    #[derive(Clone, Reflect)]
    struct Level {
        world: World,
        score: u32,
    }
    #[derive(Clone, Reflect)]
    struct Deep {
        level: Level,
        random: agentengine_world::Random,
        #[reflect(transient, default)]
        seen: u32,
    }
    #[derive(Clone, Default, Reflect, agentengine_reflect::Component)]
    #[reflect(default)]
    struct Health {
        lost: u32,
    }
    /// The engine has one too.
    #[derive(Clone, Default, Reflect, agentengine_reflect::Component)]
    #[reflect(default)]
    struct Flash {
        ticks: u32,
    }
    impl Game for Deep {
        const NAME: &str = "deep";
        type Command = ();
        fn types(types: &mut Types) {
            types.add::<Health>().add::<Flash>();
        }
        fn new(start: &mut Start) -> Result<Self> {
            let mut world = start.world();
            let one = world.spawn("one");
            world.with(one, Transform::default()).with(one, Mesh::ball(0.5)).with(one, Health::default());
            world.insert(one, Flash::default());
            Ok(Self { level: Level { world, score: 0 }, random: agentengine_world::Random::new(1), seen: 0 })
        }
        fn step(&mut self, _: &mut Step<()>) {}
        fn world(&self) -> Option<&World> {
            Some(&self.level.world)
        }
    }

    #[test]
    fn defaults_are_left_out_down_to_a_component() {
        let session =
            crate::session::Session::<Deep>::new(1, None, std::env::temp_dir().join("no such folder")).unwrap();
        let game = &session.state.game;
        let one = json!({"id": "0v0", "flash": {"ticks": 0}, "health": {"lost": 0}, "mesh": {"ball": {}},
            "transform": {"position": [0.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0, 1.0]}});
        let all = json!({"level": {"world": {"one": one}, "score": 0}, "random": {"state": 1}, "seen": 0});
        for (path, value) in [
            ("", &all),
            ("level", &all["level"]),
            ("level/world", &all["level"]["world"]),
            ("level/world/on*", &one),
            ("level/world/one/transform", &one["transform"]),
        ] {
            let (parts, left) = brief(game, path, None).unwrap();
            assert_eq!(&parts[0].1, value, "{path}");
            assert_eq!(left.defaults, if path.ends_with("transform") { 1 } else { 2 }, "{path}");
        }
        let (short, left) = brief(game, "level/world/one", Some(3)).unwrap();
        assert_eq!((&short[0].1["transform"], left.defaults), (&one["transform"], 2));
        let (field, left) = brief(game, "level/world/one/transform/scale", None).unwrap();
        assert_eq!((&field[0].1, left.defaults), (&json!([1.0, 1.0, 1.0]), 0));
        let told = crate::describe::describe::<Deep>(session.base(), "").unwrap();
        assert!(told.contains("Of the game: flash, health\n") && told.contains("Flash {\n    ticks: "), "{told}");
        let marks = marks(game, &session.base().types);
        assert_eq!(marks["world"], "level/world");
        let memory: Vec<&str> = marks["memory"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        for path in ["random/state", "seen", "level/world/*/walker/memory"] {
            assert!(memory.contains(&path), "{memory:?}");
        }
    }
}

#[cfg(test)]
mod saved {
    use super::*;
    use agentengine_reflect::TypeKind;
    use std::fmt::Write;

    /// Every field that a saved state holds, one line for each type. A game that was saved, and a recording that a game
    /// has as its test, must still fit after the engine has learned something.
    #[test]
    fn no_field_is_new_in_a_saved_state() {
        let mut shapes = known().shapes.clone();
        agentengine_nav::NavMesh::describe(&mut shapes);
        #[cfg(feature = "physics")]
        crate::physics::Physics::describe(&mut shapes);
        let mut now: Vec<String> = Vec::new();
        for shape in shapes.types() {
            let TypeKind::Struct { fields, .. } = &shape.kind else { continue };
            let held = fields.iter().filter(|field| !field.transient && !field.added);
            now.push(held.fold(format!("{}:", shape.name), |mut line, field| {
                let _ = write!(line, " {}", field.name);
                line
            }));
        }
        now.sort();
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/saved.txt");
        if std::env::var_os("AGENTENGINE_WRITE_SAVED").is_some() {
            std::fs::write(&file, now.join("\n") + "\n").unwrap();
        }
        let before = std::fs::read_to_string(&file).unwrap();
        let wrong: Vec<_> = now.iter().filter(|line| !before.lines().any(|old| old == line.as_str())).collect();
        assert!(
            wrong.is_empty(),
            "{wrong:#?}\na new field of a type that was there before needs `#[reflect(added)]`, or old saves and \
             recordings no longer fit; a type that is new itself comes into crates/game/src/saved.txt with \
             AGENTENGINE_WRITE_SAVED=1"
        );
    }
}
