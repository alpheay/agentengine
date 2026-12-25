# How do I notice that somebody walks into an area?

<!-- world: flat -->
<!-- words: trigger, OnTriggerEnter, OnTriggerEnter2D, Area2D, Area3D, body_entered, sensor, zone, region, enter, exit, leave, overlap, event, OnComponentBeginOverlap, collision, collide -->

A collider with `sensor = true` stops nobody and tells who comes and goes. After the physics, `entered` and `left` name
them, each in one tick only.

```toml
[entities.zone]
at = [12, 3.5]
shape2 = { form.rect.size = [3, 3], fill = "#ffd25744", layer = -1 }
collider2 = { shape.box.size = [3, 3], sensor = true }
```

```rust
// In `struct State`:
pub inside: bool,
// In `Ok(Self { .. })` of `new`:
inside: false,
// In `step`, after the physics:
if let (Some(zone), Some(player)) = (self.world.find("zone"), self.world.find("player")) {
    if self.physics.entered(zone).any(|touch| touch.b == player) {
        self.inside = true;
        step.sound("power", ());
    }
    if self.physics.left(zone).any(|touch| touch.b == player) {
        self.inside = false;
    }
}
```

`touch.a` is always the one that you ask for, and `touch.b` the other. A collision with something solid is the same
without `sensor`, and `touch.impulse` tells how hard it was.

```sh
agentengine run "step 5; expect inside == false; hold d; until inside --max 200; shot; until inside == false --max 200"
```
