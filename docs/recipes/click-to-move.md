# How does somebody go where I click, around everything in the way?

<!-- world: space -->
<!-- words: NavMeshAgent, SetDestination, NavigationAgent3D, NavMesh, navmesh, navigation, pathfinding, path finding, path, A*, AStar, AStarGrid2D, MoveToLocation, point and click, isometric camera, click to move, RTS, strategy, go to, walk to, around obstacles, NavMeshObstacle, NavigationObstacle3D, carve, loose crates, gate, slow ticks -->

Whoever has a `walker` goes to its `goal` around all that is solid and around others. Nothing has to be baked: the
ground to walk on is found from the colliders, and again when they change. `input.ground(0.)` is the place under the
pointer.

```toml
[entities.camera]
rig = { kind = "top", target = "worker", distance = 16 }

[entities.worker]
at = [-3, 0, 4]
character = {}
animator = { model = "mannequin", graph = "person" }
material.color = "#4f8fd0"
turns = {}
walker = { speed = 4, approach = true }     # `approach`: as near as it gets when there is no way.
```

```rust
// In `enum Command`:
Go(Vec3),
// In `controls`:
if input.pressed("mouse left")
    && let Some(to) = input.ground(0.)
{
    send.push(Command::Go(to));
}
// In `step`, with the other commands:
Command::Go(to) => {
    if let Some(walker) = self.world.find("worker").and_then(|who| self.world.get_mut::<Walker>(who)) {
        walker.go(*to);
    }
    step.decal(&mut self.world, "target", *to, Vec3::UP, 1.);
}
// In place of `if self.menu || self.is_won()`:
Mouse::Visible
```

What stands still is ground or wall, and each change of it makes the ways around it anew: a gate that has opened is
noticed after a quarter of a second. For a pile of crates that fall and come to rest again and again that is too much
work, and ticks get slow. Give each of them `obstacle = { radius = 0.4, height = 0.8 }`: walkers go around it then, and
the ways stay as they are. A gate that somebody has to open first gets a `link` through it with `wait = true`.

`walker.go(entity)` follows somebody, `walker.stop()` stands still, `walker.has_arrived()` asks. In a flat game it is
`step.navigate2`, with walls from the tiles.

```sh
agentengine run "step 5; send go [-4, 0, -4]; step 60; shot --overlay nav; until world/worker/walker/state == arrived --max 900; expect world/worker/transform/position/z < -3.5"
```
