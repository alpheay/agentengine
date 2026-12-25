# How do I change gravity, or turn it over?

<!-- world: flat -->
<!-- words: gravity, low gravity, zero gravity, no gravity, moon, anti gravity, flip, upside down, gravity scale, gravityScale, gravity_scale, Physics.gravity, float, space, top-down without gravity, VVVVVV -->

The physics has one gravity for all bodies, `gravity_scale` changes it for one, and a character of a new game brings its
own, because a jump should feel right whatever pulls the crates.

```rust
// In `struct State`:
pub flipped: bool,
// In `Ok(Self { .. })` of `new`:
flipped: false,
// In `enum Command`:
Flip,
// In `settings`:
settings.bindings.action("flip", ["g", "pad north"]);
// In `controls`:
if input.pressed("flip") {
    send.push(Command::Flip);
}
// In `step`, with the other commands:
Command::Flip => self.flipped = !self.flipped,
// In `step`, before the physics:
let up = if self.flipped { -1. } else { 1. };
self.physics.gravity = Vec2::new(0., -9.81 * up); // `Vec2::ZERO` for a game seen from above.
self.world.each::<(&Player, &mut Character2, &mut Transform2)>(|_, (_, character, place)| {
    character.up = Vec2::new(0., up);
    place.scale.y = up; // It stands on its head.
});
```

G lets everything fall up, and the player walks below the platforms. One balloon is `body2.gravity_scale = -0.2`.

```sh
agentengine run "set world/player/transform2/position [16.5, 3]; step 5; press g; step 50; expect world/player/character2/on_ground; expect world/player/transform2/position/y > 4; expect world/crate-1/transform2/position/y > 4; shot"
```
