# How do I move the player to another place at once?

<!-- world: flat -->
<!-- words: teleport, teleporter, portal, warp, move to position, set position, transform.position, global_position, jump to, door, cave entrance, place player -->

Write the position, and call `step.cut` in the same tick: without it one picture shows the player flying there. The
camera that follows him is there at once too, instead of gliding after him.

```toml
[entities.portal]
at = [6.5, 3]
shape2 = { form.capsule = { radius = 0.5, height = 2 }, fill = "#38c7ff88", edge = "#38c7ff", edge_width = 0.1 }
[entities.portal-out]
at = [36, 5]
shape2 = { form.capsule = { radius = 0.5, height = 2 }, fill = "#ff9f3888", edge = "#ff9f38", edge_width = 0.1 }
```

```rust
// In `step`, after the physics:
let place = |name: &str| self.world.find(name).and_then(|who| self.world.get::<Transform2>(who)).map(|it| it.position);
if let (Some(portal), Some(out), Some(player)) = (place("portal"), place("portal-out"), self.world.find("player")) {
    let own = self.world.get_mut::<Transform2>(player).expect("the player is somewhere");
    if own.position.distance_to(portal) < 0.7 {
        own.position = out;
        step.cut(player);
        step.sound("whoosh", out);
        step.effect_for(&mut self.world, "magic", out, 0.6);
    }
}
```

The blue door leads to the orange one, and the picture is there at once. With two doors that lead to each other wait
until the player has left the second one.

```sh
agentengine run "hold d; until world/player/transform2/position/x > 30 --max 200; step 1; shot; expect world/player/transform2/position/x > 35"
```
