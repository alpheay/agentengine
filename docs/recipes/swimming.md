# How does somebody swim?

<!-- world: flat -->
<!-- words: swim, swimming, water, buoyancy, float, dive, underwater, pool, BuoyancyEffector2D, fluid, drown, river -->

In the water a character is pulled much less, is slowed down, and each press is a stroke upwards. A sensor tells who is
in it.

```toml
[entities.lake]
at = [18, 1.4]
shape2 = { form.rect.size = [6, 3.2], fill = "#3f8fe055", layer = 5 }
collider2 = { shape.box.size = [6, 3.2], sensor = true }
[entities.bottom]
at = [18, -0.5]
shape2 = { form.rect.size = [8, 1], fill = "#c2b280" }
solid = {}
```

```rust
// In `struct State`:
pub wet: bool,
// In `Ok(Self { .. })` of `new`:
wet: false,
// In `step`, before the physics:
if let (Some(lake), Some(player)) = (self.world.find("lake"), self.world.find("player")) {
    let wet = self.physics.touching(lake).iter().any(|touch| touch.b == player);
    if wet != self.wet {
        step.sound("step-water", ());
        let at = self.world.get::<Transform2>(player).map(|place| place.position).unwrap_or_default();
        step.effect(&mut self.world, "splash", at);
    }
    self.wet = wet;
    let character = self.world.get_mut::<Character2>(player).expect("the player has one");
    if wet {
        character.gravity = Some(6.);
        character.walk.x *= 0.5;
        character.velocity *= 0.95; // Water holds back whatever moves in it.
        if jump {
            character.velocity.y = 3.5;
        }
    }
}
```

The player sinks slowly, a held Space brings him up, and at the surface he can jump out. `move/platformer` has
`pool = {}` for this, and in space `step.water(..)` tells how high the waves are.

```sh
agentengine run "set world/player/transform2/position [18, 2.6]; step 40; expect wet; expect world/player/transform2/position/y < 1.7; shot; hold space; step 60; expect world/player/transform2/position/y > 1.8"
```
