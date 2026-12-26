# agentengine-scene

Scenes and prefabs as text files that agents write, compare and reload, for the entities of
[`agentengine-world`](../world). A folder has `scenes/*.toml`, `prefabs/*.toml` and, for constants that
all of them can use, `values.toml`. The name of a file is its path without the folder and `.toml`.

```rust
use agentengine_core::Vec3;
use agentengine_reflect::{Component, Reflect, json};
use agentengine_scene::{Edits, Scenes, summary};
use agentengine_world::{Types, World};

#[derive(Clone, Reflect, Component)]
struct Health { now: i32, #[reflect(default = 100)] most: i32 }
#[derive(Clone, Reflect, Component)]
struct Gun { damage: f32, #[reflect(default)] aims_at: Option<agentengine_world::Entity> }

# fn main() -> agentengine_core::Result<()> {
let mut types = Types::new();
agentengine_scene::types(&mut types); // `transform`, `transform2` and `origin`.
types.add::<Health>().add::<Gun>();

// A game uses `Scenes::open("assets")`.
let mut scenes = Scenes::from_texts([
    ("prefabs/hero.toml", r#"
        health = { now = 80 }
        [parts.gun]                    # An entity inside, called `player.gun` if this is `player`.
        gun = { damage = 5 }
    "#),
    ("scenes/level.toml", r#"
        values = { strong = 300 }      # Used as "$strong".
        [entities.player]
        prefab = "hero"
        at = [0, 1, 0]
        health.most = "$strong"        # One field. The rest is as in the prefab.
        parts.gun.gun = { damage = 9, aims_at = "wolf-2" }
        [entities.wolf]
        at = { ring = 5, radius = 8 }  # wolf-1 to wolf-5. Also a list, grid, line, scatter, letter.
        health.now = 20
    "#),
]);
assert!(scenes.check(&types).is_empty()); // All mistakes and warnings of all files.

let mut world = World::with_types(types);
scenes.load(&mut world, "level")?;
scenes.spawn(&mut world, "hero", "friend", Vec3::new(3., 0., 0.))?;
scenes.spawn(&mut world, "hero", "", json!({"health": {"now": 5}, "parts": {"gun": {"gun": {"damage": 1}}}}))?;

// Somebody edits a file. The game asks `scenes.edits()` when a watcher tells of a change.
let text = scenes.text("scenes/level.toml").unwrap().replace("now = 20", "now = 30");
let changes = scenes.reload(&mut world, &Edits::new().write("scenes/level.toml", text)).unwrap();
assert_eq!(summary(&changes), "~ wolf-1/health/now: 20 -> 30, and the same for 4 more\n");

let source = scenes.where_from(&world, "player/health/now")?;
assert_eq!(source.lines[0].0, "prefabs/hero.toml");
println!("{}{source}", scenes.outline(world.types(), "level")?);
let file = scenes.to_text(&world, "level")?; // What lives now, as a file.
assert_eq!(Some(file.text.as_str()), scenes.text(&file.path));
# Ok(())
# }
```

`describe(&types)` is the whole format with all components as short text for an agent, `schema(&types)` a JSON Schema.
`homes(&world, path)` tells all places where a value can be written, for one entity or for all of a prefab, and `put`
writes it there with the comments and the order of the file. More: `unload`, `adopt` (make an entity part of a scene, so
that it is written), `to_prefab`, `diff`, `extends`, `needs` and `remove`.

## Rules

- A mistake is a `Fault` with file, line, the closest name and what is allowed. It has no column of its own, so its cause
  ends with `(column 7)`. The cause of a warning begins with `warning: `, see `is_warning`. `load`, `spawn` and `reload`
  do all or nothing: after a fault the world is as before.
- `include = ["base", "props/*"]` makes other scenes a part of this one. A `*` is any text without a `/`, so that is all of
  one folder in the order of the names: a new file belongs to the scene without a change in a shared one. No file means
  itself, and `check` warns when nothing fits. Two that make the same entity are a mistake, unless one includes the other.
- The same files and calls give the same entities with the same ids. They appear in the order of the file, an
  included scene first and an entity before its parts.
- A table changes only the fields that it names. Lists and maps are replaced as a whole. `remove` comes
  before the changes for a component, so removing and setting it starts afresh.
- A name is looked for inside the entity that says it, then around it. `"."` is itself, `".."` the one
  around it, `"/gun"` begins at the top. It can stand further down in the file.
- Everything made has an `Origin`: file, name in the file, and the `group` of its `load` or `spawn`. It is in
  saves, so a loaded game can be reloaded and written too. A loaded scene is an entity called `scene.level`.
- A component can bring parts, see `Maker` in [`agentengine-world`](../world): a plan of rooms brings its walls. They are
  parts like those in the file. So a file can change one, `parts.door-1.light = {}`, or remove it, `remove = ["parts.door-1"]`,
  and a mistake in them is told at the field, or at the letter of a text, that asked for it.
- `reload` applies what differs between the old and the new **file**. What the game has changed since stays, and what it
  has removed stays away. It is no command of the simulation, so a recording that runs is only true up to it, unless the
  list of changes is empty. Keep `scenes.hash()` with a recording: it is the same as long as the files mean the same.
- `to_text` gives the same state again, bit for bit. What a file cannot say is in its `notes`.

## Speed

In release on an Apple M5 Pro: 10,000 spawns of a prefab take 1.0 ms with one entity and 3.9 ms with three,
13 ms if all get names. A scene with 10,000 entities takes 22 ms from text to world and 3.3 ms the second
time, 27 ms to check, 32 ms to reload after an edit and 186 ms to write.

`cargo test -p agentengine-scene`. `SEEDS=300..9000` makes the random tests look for longer. Measure with
`cargo test -p agentengine-scene --release --test scene speed -- --ignored --nocapture`.
