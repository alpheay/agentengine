# How do coins fly to the player who comes near?

<!-- world: flat -->
<!-- words: magnet, attract, pickup, pick up, collect, collectible, coin, vacuum, move towards, MoveTowards, move_toward, homing, seek, suck, items -->

In each tick everything within reach goes a step towards the player, faster the nearer it is. `move_toward` never goes
past its goal.

```rust
// In `step`, before the physics:
let player = self.world.find("player").and_then(|who| self.world.get::<Transform2>(who)).map(|place| place.position);
if let Some(player) = player {
    self.world.each::<(&Coin, &mut Transform2)>(|_, (_, place)| {
        let far = place.position.distance_to(player);
        if far < 4. {
            place.position = place.position.move_toward(player, (5. - far) * 4. * step.seconds);
        }
    });
}
```

Coins four units away begin to move and are taken without a jump. A rocket that follows somebody turns its velocity in
the same way, by a part in each tick.

```sh
agentengine run "set world/player/transform2/position [10, 3]; step 14; shot; step 60; expect taken > 1"
```
