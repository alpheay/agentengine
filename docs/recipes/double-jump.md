# How do I add a double jump, and why does my jump feel bad?

<!-- world: flat -->
<!-- words: double jump, air jump, jump, jumping, coyote time, jump buffer, jump buffering, floaty jump, variable jump height, wall jump, platformer, gravity, landing, flap, flappy bird, jump in the air -->

A new game already forgives: a press counts if it comes 8 ticks too early or 6 ticks after an edge, holding the key
jumps higher, and falling is faster than rising. A second jump is a number that the ground gives back.

```rust
// In `struct State`:
/// Jumps that are left in the air.
pub spare: u32,
// In `Ok(Self { .. })` of `new`:
spare: 0,
// In place of `self.world.each::<(&mut Player, &mut Character2)>(|_, (player, character)| {`:
let spare = &mut self.spare;
let mut puff = None;
self.world.each::<(&mut Player, &mut Character2, &Transform2)>(|_, (player, character, place)| {
    character.walk = Vec2::new(walk * player.speed, 0.);
    let pressed = jump && !player.held;
    player.wants = if pressed { 8 } else { player.wants.saturating_sub(1) };
    player.stood = if character.on_ground { 6 } else { player.stood.saturating_sub(1) };
    player.held = jump;
    if character.on_ground {
        *spare = 1;
    }
    const PULL: f32 = 42.;
    let again = pressed && player.stood == 0 && *spare > 0;
    if again || player.wants > 0 && player.stood > 0 {
        (player.wants, player.stood) = (0, 0);
        character.jump = if again { 0. } else { (2. * PULL * player.jump).sqrt() };
        character.velocity.y = (2. * PULL * player.jump).sqrt();
        if again {
            *spare -= 1;
            puff = Some(place.position);
        }
    }
    character.gravity = Some(if jump && character.velocity.y > 0. { PULL } else { 75. });
});
if let Some(at) = puff {
    step.effect(&mut self.world, "dust", at);
    step.sound("jump", at).pitch = 1.4;
}
```

`agentengine motion "press space --for 20; step 60"` measures the jump and says whether it floats. `move/platformer`
also jumps off walls.

```sh
agentengine run "step 20; hold space; step 18; release space; step 3; expect spare == 1; press space --for 15; step 12; expect spare == 0; shot; expect world/player/transform2/position/y > 6; until world/player/character2/on_ground --max 200; step; expect spare == 1"
```
