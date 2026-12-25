# agentengine-land

Terrain from a few numbers, what grows on it, and decals: components, and the heights and places that they stand for.
It needs no graphics card and no clock. The same numbers give the same land, forest and colliders on every computer.
`agentengine-game` draws all of it and gives it to the physics.

```rust
use agentengine_core::{Vec2, Vec3};
use agentengine_land::*;

let land = Terrain { kind: Landform::Hills, size: Vec2::splat(200.), height: 30., seed: 7, ..Terrain::default() };
let mut field = Field::new(&land, None).unwrap();
let bed = Stamp::Dig { at: Vec2::new(40., 0.), radius: 20., depth: 3., soft: 8., level: None };
field.stamp(&[Placed::still(bed)]);
let spot = field.spot(12.5, -30.).unwrap(); // Metres from the middle.
println!("{} m high, {} degrees steep", spot.height, spot.slope());
assert!(field.height(500., 0.).is_none());
```

| Component | |
| --- | --- |
| `terrain` | `kind` of land or a `picture` of heights, `size`, `cell`, `height`, `width` from hill to hill, `rough`, `seed`, a level middle `flat`, a `rim`, and `stamps` |
| `stamp` | One change from its entity on: `raise`, `dig`, `flatten`, `path`, `paint`. It moves and turns with it |
| `terrain_look` | A `theme`, or colors, patterns and pictures of `ground`, `path`, `shore`, `cliff`, `peak`; where cliffs begin; `faceted` for the look of paper |
| `scatter` | A `plant` made in code, `models` or `prefabs`, with `density`, `spacing`, `size`, `limits`. Solid if it is a tree, a rock or a model. A `look` beside it gives models other colors, such as those of autumn |
| `grass` | Blades and flowers in `density` for each square metre |
| `clearing`, `wind` | Where nothing grows, and how all of it moves |
| `on_ground` | The entity stands on the terrain below it |
| `decal` | A sign or a picture on whatever is there |

## Rules

- **What is drawn is what is solid.** A field has heights at the corners of a grid and two triangles between four of
  them, split from the south-west to the north-east as in the physics. From afar the picture leaves out corners that
  move nothing by more than a pixel or so.
- **Stamps work in their order,** those of the terrain before those of entities. `dig` finds the lowest place around
  it and stays below that, so water at the level of its edge does not run out. A hill beside it slides down to it.
- **Limits come before numbers.** `density` is how many there would be if every place were good. `limits` take away
  those on slopes, on paths, beside a clump and at other heights, and `spacing` the ones that stand too close.
- **A plant belongs to its ground.** The ground of a `scatter` or of `grass` is the terrain, plane or box of its own
  entity, of the one that carries it, or the terrain below it. With `radius` or `area` it needs none.
- **Prefabs are planted once,** when the land or the scatter is new or has changed. One that the game removes does not
  come back. All others are no entities: they are one shape for the physics and one draw for the picture.
- **Bodies are put on the ground once,** all else with `on_ground` stays there when the land changes.
- `Store` remembers fields and places by the hash of everything that they come from, so asking again is cheap.
  A terrain whose stamps move each tick is made anew each tick. That is for an editor and not for a game.

## Decals

`play(world, look, at, normal, size, tick)` makes one that goes by itself, at most 400 in a world, and `sweep` takes
away what has faded. `Decal::named` has scorch, hole, footprint, puddle, splat, shadow, target, ring, cursor, cone,
arrow and cross. A decal looks along -Y of its entity, and its top is at -Z. High grass hides thin lines: give such a
sign `angle = 90` and a wider `width`.

## Speed

| Apple M5 Pro, graphics card for one picture, 1920 x 1080 and 2560 x 1440 | |
| --- | --- |
| a figure on a plane | 1.8 ms, 3.1 ms |
| on hills of 320 m | 2.9 ms, 4.8 ms |
| and 1,700 trees, bushes and stones | 3.3 ms, 5.3 ms |
| and a meadow with flowers | 4.3 ms, 6.3 ms |
| and 400 decals | 4.8 ms, 7.0 ms |
| a square kilometre with 14,000 trees, bushes and stones, and a meadow | 4.6 ms, 6.7 ms |

A square kilometre in cells of a metre is made in 0.7 s, with its colliders and the mesh for walkers. It takes 0.4 GB,
most of that for the walkers, and 40 MB in a save. Afterwards a step costs 0.02 ms.

## Limits

- Land is a list of heights: no caves, no overhangs. A cave is a model with a hole in the hill hidden behind it.
- At most 2048 cells along a side, 200,000 things of one scatter, 1000 prefabs of one scatter.
- `dig` and the `shore` make the bed of a lake, and the component `water` of `agentengine-game` fills it.
- One terrain is one piece in memory. Several can lie next to each other, but their edges only fit if both have the
  same heights there, for example from two pictures.
