//! How far two things are apart, for whoever asks for `distance(player, door)` instead of a path.
use crate::bot::position;
use crate::brief::place;
use crate::game::Game;
use agentengine_core::{Fault, Result, Vec3};
use agentengine_reflect::{Value, closest, find};
use agentengine_world::{Entity, World};

/// A thing that is meant, with its place.
struct Spot {
    name: String,
    entity: Option<Entity>,
    at: Vec3,
}

/// What `find` gives, or the shortest way between two things. `None` if this is a path. With a star it is that to the
/// nearest one, whose name is in the answer.
pub fn between<G: Game>(game: &G, path: &str) -> Option<Result<Vec<(String, Value)>>> {
    let two = match agentengine_remote::distance(path)? {
        Ok(two) => two,
        Err(cause) => return Some(Err(Fault::new(cause))),
    };
    Some(shortest(game, &two))
}

fn shortest<G: Game>(game: &G, [one, other]: &[String; 2]) -> Result<Vec<(String, Value)>> {
    let (from, to) = (spots(game, one)?, spots(game, other)?);
    let mut best: Option<(f64, &Spot, &Spot)> = None;
    for a in &from {
        // A thing is not beside itself.
        for b in to.iter().filter(|b| a.entity.is_none() || a.entity != b.entity) {
            let far = a.at.distance_to(b.at);
            if best.is_none_or(|(least, ..)| far < least) {
                best = Some((far, a, b));
            }
        }
    }
    let told = |(far, a, b): (f64, &Spot, &Spot)| {
        (format!("distance({}, {})", a.name, b.name), Value::from((far * 1e4).round() / 1e4))
    };
    Ok(best.map(told).into_iter().collect())
}

/// Where something is: the name of an entity, a path to a place or to an entity, or `[x, y, z]`.
fn spots<G: Game>(game: &G, text: &str) -> Result<Vec<Spot>> {
    let wrong = |cause: String| Fault::new(cause).fix("name an entity, a path to a position, or write [x, y, z]");
    if text.starts_with('[') {
        let value = serde_json::from_str::<Value>(text).ok();
        let at = value.as_ref().and_then(vector).ok_or_else(|| wrong(format!("`{text}` is no place")))?;
        return Ok(vec![Spot { name: text.to_owned(), entity: None, at }]);
    }
    let world = game.world();
    let spot = |world: &World, entity: Entity| {
        Some(Spot { name: world.label(entity), entity: Some(entity), at: position(world, entity)? })
    };
    let prefix = world.and_then(|world| place(game, world)).filter(|prefix| !prefix.is_empty());
    if let Some(world) = world {
        // The path to an entity means the same as its name.
        let name = prefix.as_ref().and_then(|prefix| text.strip_prefix(prefix.as_str())?.strip_prefix('/'));
        let name = name.unwrap_or(text);
        if name.contains('*') && !name.contains('/') {
            let fits = |entity: &Entity| world.name(*entity).is_some_and(|own| agentengine_reflect::fits(name, own));
            let all: Vec<Spot> = world.entities().filter(fits).filter_map(|entity| spot(world, entity)).collect();
            if !all.is_empty() || name != text {
                return Ok(all);
            }
        } else if let Some(entity) = world.entities().find(|entity| world.label(*entity) == name) {
            let there = spot(world, entity).ok_or_else(|| wrong(format!("`{name}` has no place")))?;
            return Ok(vec![there]);
        }
    }
    let names = || world.into_iter().flat_map(|world| world.entities().filter_map(|entity| world.name(entity)));
    let found = find(game, text).map_err(|fault| {
        // Most often it is the name of an entity that was meant.
        if text.contains('/') { fault } else { wrong(format!("there is no `{text}`")).fix(closest(text, names())) }
    })?;
    let mut all = Vec::new();
    for (path, value) in found {
        // A part that holds an entity.
        let entity = || {
            let text = value.as_str()?;
            world?.entities().find(|entity| entity.to_string() == text).and_then(|entity| spot(world?, entity))
        };
        let at = vector(&value).or_else(|| ["position", "origin", "at"].iter().find_map(|key| vector(value.get(key)?)));
        let own = at.map(|at| Spot { name: path.clone(), entity: None, at }).or_else(entity);
        // An empty one is nowhere, such as the goal of somebody who has none.
        if own.is_none() && !value.is_null() {
            return Err(wrong(format!("`{path}` is no place")));
        }
        all.extend(own);
    }
    Ok(all)
}

/// Two or three numbers. In a flat world Z is 0.
fn vector(value: &Value) -> Option<Vec3> {
    let all: Option<Vec<f32>> = value.as_array()?.iter().map(|one| Some(one.as_f64()? as f32)).collect();
    match all?[..] {
        [x, y] => Some(Vec3::new(x, y, 0.)),
        [x, y, z] => Some(Vec3::new(x, y, z)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Start, Step};
    use agentengine_reflect::Reflect;
    use agentengine_world::Transform;

    #[derive(Clone, Reflect)]
    struct Yard {
        world: World,
        /// Where somebody has clicked.
        mark: Vec3,
        target: Option<Entity>,
        flat: [f32; 2],
        name: String,
    }
    impl Game for Yard {
        const NAME: &str = "yard";
        type Command = ();
        fn new(start: &mut Start) -> Result<Self> {
            let mut world = start.world();
            let mut put = |name: &str, x: f32, parent: Option<Entity>| {
                let entity = world.spawn(name);
                world.with(entity, Transform::at(Vec3::new(x, 0., 0.)));
                world.attach(entity, parent).map(|()| entity)
            };
            let hero = put("hero", 1., None)?;
            put("enemy-1", 9., None)?;
            // A place counts in the world, not beside the parent.
            let near = put("enemy-2", 3., Some(hero))?;
            world.spawn("rule");
            Ok(Self { world, mark: Vec3::new(1., 0., 2.), target: Some(near), flat: [1., 4.], name: "hero".into() })
        }
        fn step(&mut self, _: &mut Step<()>) {}
        fn world(&self) -> Option<&World> {
            Some(&self.world)
        }
    }

    #[test]
    fn things_are_apart() {
        let folder = std::env::temp_dir().join("no such folder");
        let session = crate::session::Session::<Yard>::new(1, None, folder).unwrap();
        let game = &session.state.game;
        let far = |text: &str| between(game, text).unwrap().map(|all| all.into_iter().next());
        for (text, name, value) in [
            ("distance(hero, enemy-1)", "distance(hero, enemy-1)", 8.),
            ("distance(hero, world/enemy-1)", "distance(hero, enemy-1)", 8.),
            // The nearest of them.
            ("distance(hero, enemy*)", "distance(hero, enemy-2)", 3.),
            // Nobody is beside themselves.
            ("distance(enemy*, enemy*)", "distance(enemy-1, enemy-2)", 5.),
            ("distance(hero, mark)", "distance(hero, mark)", 2.),
            ("distance(hero, target)", "distance(hero, enemy-2)", 3.),
            ("distance(hero, flat)", "distance(hero, flat)", 4.),
            (
                "distance([0, 0, 0], world/hero/transform/position)",
                "distance([0, 0, 0], world/hero/transform/position)",
                1.,
            ),
        ] {
            assert_eq!(far(text).unwrap(), Some((name.to_owned(), value.into())), "{text}");
        }
        assert_eq!(far("distance(hero, wolf*)").unwrap(), None);
        for (text, told) in [("hreo", "did you mean `hero`?"), ("rule", "has no place"), ("[1]", "is no place")] {
            let fault = far(&format!("distance({text}, mark)")).unwrap_err().to_string();
            assert!(fault.contains(told), "{fault}");
        }
        assert!(between(game, "world/hero").is_none());
    }
}
