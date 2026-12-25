# How does the player come back at the last checkpoint?

<!-- world: flat -->
<!-- words: checkpoint, respawn, spawn point, flag, restart, die, death, fall, retry, last place, savepoint, lives -->

Keep the place in the state and put the player there after a fall. `step.cut` tells the picture that this was no
movement, and the camera glides back after him.

```toml
[entities.flag]
at = [[13.5, 3], [22.5, 3]]
flag = {}
shape2 = { form.polygon = [[0, -1], [0.12, -1], [0.12, 0.4], [0.9, 0.75], [0, 1.1]], fill = "#d8d8e0" }
```

```rust
// At the end of `src/state.rs`:
/// Whoever touches it comes back here.
#[derive(Clone, Reflect, Component)]
pub struct Flag {}
// In `types`:
types.add::<Flag>();
// In `struct State`:
pub back: Vec2,
// In `Ok(Self { .. })` of `new`:
back: Vec2::new(3., 4.),
// In `step`, after the physics:
let (mut back, at) = (self.back, self.world.find("player").and_then(|who| self.world.get::<Transform2>(who)).cloned());
self.world.each::<(&Transform2, &Flag, &mut Shape2)>(|_, (place, _, shape)| {
    if at.as_ref().is_some_and(|at| at.position.distance_to(place.position) < 1.2) {
        (back, shape.fill) = (place.position, Color::hex(0x5fce6fff));
    }
});
self.back = back;
// In place of `place.position = Vec2::new(3., 4.);`:
place.position = self.back;
```

The flag turns green, and after a fall into the water the player stands at the flag. For more than a place, save the
whole game there: `agentengine recipes save-and-load`.

```sh
agentengine run "set world/player/transform2/position [13.5, 3]; step 5; expect back/x > 13; set world/player/transform2/position [17, -3.9]; step 20; expect world/player/transform2/position/x == 13.5 --within 0.5; shot"
```
