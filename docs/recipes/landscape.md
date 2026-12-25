# How do I make a landscape with hills, grass and trees?

<!-- world: space -->
<!-- words: terrain, Terrain, landscape, heightmap, hills, grass, trees, forest, foliage, scatter, paint terrain, Terrain3D, open world, nature, outdoor, ground, vegetation, map -->

First `agentengine add level/nature light/day`. `terrain` makes hills from a few numbers, `terrain_look` paints them by
height and slope, and a prefab of the piece strews trees, bushes, stones and grass. `flat` keeps the middle level for
the houses, and `on_ground` puts a single thing onto the ground.

```toml
# In place of the old one, all of it:
[entities.sky]
prefab = "light-day"

# In place of the old one, all of it:
[entities.ground]
at = [0, -4.794, 0]                          # So its level middle is at 0. The log of the code below tells the number.
terrain = { size = [160, 160], height = 9, width = 55, flat = 14 }
terrain_look.theme = "meadow"
parts.forest.prefab = "nature/forest"

[entities.tent]
prefab = "nature/tent"
at = [-5, 0, 3]
on_ground = {}

[entities.place]
at = [0, 0, 2]
clearing.radius = 9                          # Nothing grows here.
```

```rust
// In `step`, after the physics:
// How high the ground is where the player is, also for whatever has no collider.
if let Some(player) = self.world.find("player") {
    let at = self.world.global(player).origin;
    if step.tick.0.is_multiple_of(120)
        && let Some(ground) = step.ground(&self.world, at)
    {
        step.log(json!({"height": ground.at.y(), "stands": at.y()}));
    }
}
```

`describe terrain` has the numbers, such as `seed` for another landscape or `picture` for heights of your own.
`agentengine add material/water` has a lake, `light/golden` an evening.

```sh
agentengine run "step 20; hold w; step 40; release w; shot; expect world/player/character/on_ground; expect world/player/transform/position/y > -1"
```
