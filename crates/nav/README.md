# agentengine-nav

Paths over grids and navigation meshes, and walkers that follow them and get past each other. It needs no
graphics card, no window and no clock: the same calls give the same steps on every computer.

```rust
use agentengine_core::{Aabb, Vec3};
use agentengine_nav::*;
use agentengine_world::{Transform, World};

# fn main() -> agentengine_core::Result<()> {
let v = Vec3::new;
let mut mesh = NavMesh::build(NavSettings::default(), [
    ("floor", Piece::block(Aabb::new(v(0., -1., 0.), v(20., 1., 10.)))), // Or `Piece::triangles` of a level.
    ("wall", Piece::block(Aabb::new(v(9., 0., 0.), v(1., 3., 10.)))),
])?;
mesh.put_link("gate", Link::new(v(8., 0., 5.), v(11., 0., 5.)).wait())?;

let mut world = World::default();
let guard = world.spawn("guard");
world.with(guard, Transform::at(v(2., 0., 2.))).with(guard, Walker::default().with_goal(v(18., 0., 2.)));

for _tick in 0..600 {
    for event in navigate(&mut world, &mesh, 1. / 60.) { // Once in each step of the game.
        if let Happened::WaitsAtLink(_name) = event.happened {
            world.get_mut::<Walker>(event.entity).unwrap().cross(); // The gate is open now.
        }
    }
}
assert!(world.get::<Walker>(guard).unwrap().has_arrived());
assert!(mesh.path(v(2., 0., 2.), v(18., 0., 2.))?.length() > 16.);
mesh.open_link("gate", false);
println!("{}", mesh.explain(v(2., 0., 2.), v(18., 0., 2.)).unwrap()); // Why not, and what to do about it.

let mut grid = Grid::parse("
    ...#.
    .5.#.
    .....")?; // `#` is blocked, `5` costs as much as five.
let cell = agentengine_core::Vec2i::new;
assert_eq!(grid.path(cell(0, 0), cell(4, 2))?.last(), Some(&cell(4, 2)));
assert!(grid.distances(cell(0, 0), 3.).cells().count() < 13); // Where can it go with 3 moves?
grid.block(cell(3, 0));
assert_eq!(grid.path(cell(0, 0), cell(4, 2)), Err(NoPath::Islands));
# Ok(())
# }
```

- `Grid`: `block`, `open`, `set_cost`, `set_costs`, `path`, `distances`, `flow` for many with one goal,
  `line_of_sight`, `smooth`.
- `NavMesh`: `put` and `remove` pieces while the game runs, `Piece::zone` for areas such as mud, `put_link` for
  doors, ladders and jumps. `path`, `path_near`, `path_for`, `reachable`, `nearest`, `ray`, `random_point`, `explain`,
  `problems`.
- `Walker` is somebody who walks to a point or an entity, `Obstacle` something else to go around. With
  `moves: false` the game moves the walker with the velocity `wanted`, for example with a physics engine. With
  `approach: true` it goes as near as it can when there is no way to its goal: its state is `Approaching`, there it
  is `Stuck`, and it goes on when a way opens. Without it, it stops where it is.
- `navigate` works with a `&NavMesh` or a `&Grid`. `navigate_with` takes the `work` for each tick, what is `passing` by,
  such as the bodies of a physics engine, and `only` for games with several meshes: people on one and giants on another.
  `explain` tells about all who are stuck.
- `overlay()` of a mesh or a grid and `Overlay::walkers(&world)` give lines and labels to draw.
- Call `types` at the start, so that scenes and saves know the components.

## Rules

- Points are on the ground, in metres, with Y up. Cells of a grid go to the right and forward: `(x, y)` is at
  `(x, 0, -y)` in space, see `flat` and `ground`. Walkers with a `Transform2` use `(x, y)` as it is.
- A position is at the feet. Set `lift` if the transform is somewhere else. A walker has no parent, or one at the
  origin without a turn, such as a level that holds it.
- The mesh is made for one radius and height. A walker may be slimmer, not wider.
- A mesh follows only from its settings, pieces and links, not from the order of changes. That is also what is
  saved: loading builds it again. Only `version`, which the hash counts too, is the number of changes.
  `problems()` names links without ground.
- What walkers remember is in their component, so a save in the middle of a crowd goes on the same.
- Searches are limited by `work`, never by time. Who gets no path in this tick has the state `Planning`, or goes
  on along the old path.
- Who is in a door goes first, and so does who comes out of it. Where nobody can get past anybody, such as in
  an alley, walkers squeeze past each other after their `patience`, and only there they overlap much.
- Where all ground costs the same, a path is the shortest one on the map. With costs it can be a little longer.

## How fast

`cargo run --release -p agentengine-nav --example nav_times` on an Apple M5 Pro:

| | |
|---|---|
| a path on a grid of 512x512 cells, one fifth blocked | 0.5 ms, in rooms with costs 3.1 ms |
| a flow field for that grid; where one gets in 20 moves | 8 ms; 0.1 ms |
| a mesh of 200x200 m from 100,000 triangles; one crate more | 25 ms; 5 ms |
| 1,000 paths of 105 m across it | 21 ms |
| a tick with 1,000 walkers | 1.1 ms, at most 3 ms |

The examples `pictures` and `crowds` draw meshes and crowds to a folder. Look at them after a change:
`crowds` also prints how many arrive, how long it takes and how far they overlap.

`cargo test -p agentengine-nav`
