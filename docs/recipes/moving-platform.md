# How do I make a platform that moves and carries the player?

<!-- world: flat -->
<!-- words: up and down, moving platform, lift, elevator, AnimatableBody2D, kinematic, carry, ride, platform, ping pong, path, waypoint, back and forth -->

A body of the kind `kinematic` goes where the game puts it, pushes what is in its way, and carries whoever stands on it.
Write its velocity, not its place, and turn around at the ends.

```toml
[entities.lift]
at = [18, 2.6]
shape2 = { form.rect = { size = [3, 0.5], corner = 0.1 }, fill = "#8d6bd1", layer = 1 }
solid = {}
body2 = { kind = "kinematic", velocity = [2, 0] }
shuttle = { from = [16.6, 2.6], to = [19.6, 2.6], speed = 2 }
```

```rust
// At the end of `src/state.rs`:
/// Goes from one place to another and back.
#[derive(Clone, Reflect, Component)]
pub struct Shuttle {
    pub from: Vec2,
    pub to: Vec2,
    pub speed: f64,
    #[reflect(default)]
    pub back: bool,
}
// In `types`:
types.add::<Shuttle>();
// In `step`, before the physics:
self.world.each::<(&Transform2, &mut Body2, &mut Shuttle)>(|_, (place, body, shuttle)| {
    let way = if shuttle.back { shuttle.from - place.position } else { shuttle.to - place.position };
    if way.length() < 0.1 {
        shuttle.back = !shuttle.back;
    } else {
        body.velocity = way.normalized() * shuttle.speed;
    }
});
```

The platform crosses the water and comes back, and the player who stands on it rides along without any key. In space it
is the same with `Transform` and `Body`, or `opens` of `level/doors` with `by.beat`.

```sh
agentengine run 'set world/player/transform2/position [18, 4]; step 40; expect world/player/character2/on_ground; let x = world/player/transform2/position/x; step 40; expect world/player/transform2/position/x != $x; expect world/player/transform2/position/y > 2.8; shot; until world/lift/shuttle/back == true; until world/lift/shuttle/back == false'
```
