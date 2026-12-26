# agentengine-reflect

State that describes itself. One derive gives a type everything that agents, saves and replays need, so a new
field can be queried, changed, hashed, saved and looked up in the documentation without more code.

```rust
use agentengine_core::Vec3;
use agentengine_reflect::{Reflect, find, load, save, state_hash, write};

/// Somebody who can be hurt.
#[derive(Reflect, Default)]
#[reflect(default)] // Missing fields come from `Default`.
struct Player {
    position: Vec3,
    /// At zero the game is over.
    #[reflect(min = 0, max = 100)]
    health: i32,
    items: Vec<Item>,
}

#[derive(Reflect)]
enum Item {
    Key,
    Potion { strength: f32 },
}

# fn main() -> agentengine_core::Result<()> {
let mut player = Player { health: 80, items: vec![Item::Potion { strength: 0.5 }], ..Player::default() };
write(&mut player, "position/y", "2.5")?;
write(&mut player, "items/1", "key")?; // The place after the last appends.
assert_eq!(find(&player, "items/*/potion/strength")?, [("items/0/potion/strength".to_owned(), 0.5.into())]);
assert!(write(&mut player, "helth", "3").unwrap_err().fix.contains("`health`"));
assert!(write(&mut player, "health", "300").is_err()); // Nothing has changed.

let (again, notes) = load::<Player>(&save(&player))?;
assert_eq!(state_hash(&again), state_hash(&player));
assert!(notes.is_empty());
# Ok(())
# }
```

| Attribute | On | Effect |
|---|---|---|
| `#[reflect(default)]` | type | A file may leave out any field; `Default` of the type fills it |
| `#[reflect(text = "like")]` | struct | A text alone is this field, with the default for all others: `"oak"` is `{"like": "oak"}` |
| `#[reflect(check = function)]` | struct | `fn(&Self, &Value, &mut Reader)` sees what was read, and tells what is wrong with it as a whole |
| `#[reflect(default = 3.0)]`, `#[reflect(default)]` | field | The same for one field |
| `#[reflect(min = 0, max = 100)]` | field | Checked in what people and agents write. A save is not: what a game has done must load |
| `#[reflect(was = "hp")]` | field, variant | The name in older saves |
| `#[reflect(also = LENS)]` | field | A second way to write a number, an [`Also`](src/also.rs): `lens = 35` for `fov`. Only the field is state |
| `#[reflect(transient)]` | field | Can be seen and set, but is neither hashed nor saved |
| `#[reflect(added)]` | field | Came later: neither hashed nor saved while it has its default, so older recordings and saves still fit |
| `#[reflect(skip)]` | field | Not there at all. It starts as `Default` |
| `#[reflect(live)]` | field | Changes by itself, such as a velocity: `Shapes::shorten` keeps it also at its default |
| `#[reflect(memory)]` | field | A note of the code for itself, which `Shapes::shorten` leaves out and names |
| `#[component(name = "...")]` | component | Instead of the type in `snake_case` |

`#[derive(Component)]` lets entities of [`agentengine-world`](../world) carry the type. `#[derive(Key)]` lets an
enum without data be the key of a `BTreeMap`.

## Rules

- A variant without data is its name in `snake_case`, `"key"`. One with data is an object with one part,
  `{"potion": {"strength": 0.5}}`, and so are the paths. A struct or variant with one field and no name
  stands for that field.
- `copy_with(state, reader)` makes in memory what a save and a load would give, so a field with `skip` begins anew, in a
  sixth of the time or less. A type written by hand goes the way of a save until it has a `copy_state` of its own: often
  `Some(self.clone())`.
- `to_value()` is for looking, `to_save()` for reading again. Only a hand-written implementation has a reason to
  let them differ. A `f32` is shown with the fewest digits that give it back.
- An object given to `set_at` changes only the fields that it names. A list is replaced. `null` empties an
  `Option` and removes the key of a map.
- What people write is read by a strict `Reader`: an unknown field or a missing one without a default is a
  problem, and all problems are told at once. A save is read by a tolerant one, so it survives new and
  removed fields.
- A rotation can be written as `[x, y, z]` in degrees, a colour as `"#ff8800"` or `"orange"`.
- There is no `HashMap`: its order differs between runs, and the hash with it.
- `Shapes::text()` describes types with their comments, limits and defaults. `Shapes::json_schema()` gives
  the same to tools. So write a comment on a field where its name does not say enough.

`cargo test -p agentengine-reflect`
