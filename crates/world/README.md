# agentengine-world

Entities with components, for games of any kind. Everything in a world can be queried, changed, hashed,
saved and replayed without more code, because every component is a [`Reflect`](../reflect) type.

```rust
use agentengine_core::Vec3;
use agentengine_reflect::{Component, Reflect, find, write};
use agentengine_world::{Transform, Types, Without, World};

#[derive(Clone, Reflect, Component)]
struct Speed(Vec3);
#[derive(Clone, Reflect, Component)]
struct Frozen;

# fn main() -> agentengine_core::Result<()> {
let mut types = Types::new();
types.add::<Frozen>(); // So that others can name it before the program uses it.
let mut world = World::with_types(types);
let player = world.spawn("player");
world.with(player, Transform::default()).with(player, Speed(Vec3::RIGHT));

// A system is a function. Call it from the step of the game.
fn travel(world: &mut World, seconds: f64) {
    world.each::<(&mut Transform, &Speed, Without<Frozen>)>(|_entity, (transform, speed, ())| {
        transform.position += speed.0 * seconds;
    });
}
travel(&mut world, 0.5);

assert_eq!(find(&world, "player/transform/position/x")?[0].1, 0.5);
write(&mut world, "player/frozen", "{}")?; // Agents can add components too.
assert!(world.has::<Frozen>(player));
# Ok(())
# }
```

- `spawn(name)`, `spawn_unnamed`, `despawn`, `insert`, `with`, `remove`, `get`, `get_mut`, `has`.
- `each::<Q>(visit)` changes many at once, `all::<T>()` reads one type, `having::<Q>()` gives a list so that the
  world can change meanwhile, `first::<T>()` finds a singleton, `find(name)` an entity.
- `attach(child, parent)`, `parent`, `children`, `global`. A child goes with its parent.
- `Transform` for space, `Transform2` for flat games. `Random` for random numbers that a replay repeats.
- `Types` are the components that scene files, saves and agents can name. What the program inserts is added
  by itself, but a scene can be the first to use a type, so a game lists its types at the start.
  A component that the engine gets later is added with `offer`: a game that has one of this name keeps its own.
- `AnyComponent` holds a component of a type that is only known by name: `Types::read`, `World::put`,
  `copy_component`, `component_names`. With `Later` in the `Reader`, files can name entities that do not exist
  yet. [`agentengine-scene`](../scene) is made of these.
- `Maker` is a component that brings parts: `types.add_maker::<Plan>()`. Where a file or `spawn` puts one, its parts
  are made too, as if the file had them below `parts`. A game gets the trait as `agentengine_game::world::Maker`.

- `types.files::<Cake>("cakes")` makes every `assets/cakes/*.toml` a `Cake`, and `world.files::<Cake>().get("lemon")` has
  it: for things, talks and tasks. A game reads them before it begins and again when one changes. They are no part of the
  state. `Types::take_files` gives them to a world without a game, as in a test. `types.texts::<Poem>("poems", "txt",
  "how one is written", read)` is the same for texts that are no TOML, and `check_files` looks for what is wrong between
  files, such as a name that no other file has. With `scenes_in("levels")` a game can begin with each file of a folder.

## Rules

- Entities are visited by index, and a new one takes the lowest free index. So the order depends only on
  what happened, not on memory, threads or a save in between.
- A name is unique: a second `crate` is called `crate-2`. An entity without a name is `#` and its index in
  paths. A name never contains `/`, `*` or `#`. No component is called `id` or `parent`.
- An `Entity` in a component is a handle that notices when its entity is gone: `get` gives `None`.
  In a path it can be written by name: `gun/target/who` to `ship`.
- The hash counts handles too, so the same things after another history of spawning have another hash.
- One `each` cannot name a type twice, and inside it the world is borrowed. Collect with `having` first
  when a system needs other entities.
- `version::<T>()` changes with every access that could change a component of this type. Another world never has the same
  one, but for a copy until somebody changes the type in it. It is only good to compare, and no part of the state.

`cargo test -p agentengine-world`
