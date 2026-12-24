//! What somebody who reads the state can do without: settings of the engine's components that have their default, and
//! what the engine only remembers for itself. The components of a game are always whole, because nobody but the
//! game knows what a zero in them means.
use crate::game::Game;
use agentengine_core::Result;
use agentengine_reflect::{Kind, LeftOut, Reflect, Shape, Shapes, Value, find, json, outline};
use agentengine_remote::Brief;
use agentengine_world::{Types, World};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The components of the engine.
struct Known {
    shapes: Shapes,
    parts: BTreeMap<&'static str, Shape>,
}

fn known() -> &'static Known {
    static KNOWN: OnceLock<Known> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let (mut types, mut shapes) = (Types::default(), Shapes::default());
        crate::look::types(&mut types);
        let parts = types.shapes(&mut shapes);
        Known { shapes, parts }
    })
}

/// The path of the world in the state. `None` when it is behind a pointer.
fn place(item: &dyn Reflect, world: &World) -> Option<String> {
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

/// Like `find`, or like `outline` with a depth. A path to a single field has all of its answer.
pub fn brief<G: Game>(game: &G, path: &str, depth: Option<usize>) -> Result<Brief> {
    let parts = depth.map_or_else(|| find(game, path), |depth| outline(game, path, depth))?;
    let mut brief = Brief { parts, ..Brief::default() };
    let Some(world) = game.world().and_then(|world| place(game, world)) else { return Ok(brief) };
    let world = keys(&world);
    let mut left = LeftOut::default();
    for (path, value) in &mut brief.parts {
        let path = keys(path);
        if path.iter().zip(&world).any(|(a, b)| a != b) {
            continue;
        }
        match path.get(world.len()..).unwrap_or_default() {
            [] => {
                let inner = world.get(path.len()..).unwrap_or_default();
                let inner = inner.iter().try_fold(value, |value, key| value.get_mut(*key));
                let entities = inner.and_then(Value::as_object_mut).into_iter().flatten();
                entities.for_each(|(_, value)| entity(value, &mut left));
            }
            [_] => entity(value, &mut left),
            [_, name] => component(name, value, &mut left),
            _ => {}
        }
    }
    left.memory.sort();
    left.memory.dedup();
    (brief.defaults, brief.memory) = (left.defaults, left.memory);
    Ok(brief)
}

fn entity(value: &mut Value, left: &mut LeftOut) {
    let parts = value.as_object_mut().into_iter().flatten();
    parts.for_each(|(name, value)| component(name, value, left));
}

fn component(name: &str, value: &mut Value, left: &mut LeftOut) {
    let Some(shape) = known().parts.get(name) else { return };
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
    impl Game for Deep {
        const NAME: &str = "deep";
        type Command = ();
        fn types(types: &mut Types) {
            types.add::<Health>();
        }
        fn new(start: &mut Start) -> Result<Self> {
            let mut world = start.world();
            let one = world.spawn("one");
            world.with(one, Transform::default()).with(one, Mesh::ball(0.5)).with(one, Health::default());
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
        let one = json!({"id": "0v0", "health": {"lost": 0}, "mesh": {"ball": {}},
            "transform": {"position": [0.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0, 1.0]}});
        let all = json!({"level": {"world": {"one": one}, "score": 0}, "random": {"state": 1}, "seen": 0});
        for (path, value) in [
            ("", &all),
            ("level", &all["level"]),
            ("level/world", &all["level"]["world"]),
            ("level/world/on*", &one),
            ("level/world/one/transform", &one["transform"]),
        ] {
            let brief = brief(game, path, None).unwrap();
            assert_eq!(&brief.parts[0].1, value, "{path}");
            assert_eq!(brief.defaults, if path.ends_with("transform") { 1 } else { 2 }, "{path}");
        }
        let short = brief(game, "level/world/one", Some(3)).unwrap();
        assert_eq!((&short.parts[0].1["transform"], short.defaults), (&one["transform"], 2));
        let field = brief(game, "level/world/one/transform/scale", None).unwrap();
        assert_eq!((&field.parts[0].1, field.defaults), (&json!([1.0, 1.0, 1.0]), 0));
        let marks = marks(game, &session.base().types);
        assert_eq!(marks["world"], "level/world");
        let memory: Vec<&str> = marks["memory"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        for path in ["random/state", "seen", "level/world/*/walker/memory"] {
            assert!(memory.contains(&path), "{memory:?}");
        }
    }
}
