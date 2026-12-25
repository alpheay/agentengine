# How do I move a character, with a sprint?

<!-- world: space -->
<!-- words: CharacterController, CharacterBody3D, CharacterBody2D, move_and_slide, CharacterMovement, Rigidbody, RigidBody3D, movement, move player, walk, run, sprint, velocity, speed, player controller, third person, WASD, slope, stairs, step offset, isGrounded, is_on_floor, input, gets stuck on walls, stuck, slide along walls, slopes, stairs -->

Somebody with a `character` is moved by the physics: up slopes and steps, along walls, on platforms. The game only
writes `walk`, in metres a second, in every step. `on_ground` says whether it stands, and `velocity` is for blows and
jumps.

```rust
// In `enum Command`:
/// Faster in this tick.
Sprint,
// In `settings`:
settings.bindings.action("sprint", ["shift", "pad left stick"]);
// In `controls`:
if input.held("sprint") {
    send.push(Command::Sprint);
}
// In `step`, with the other commands:
Command::Sprint => sprint = 1.7,
// In place of `let (mut walk, mut jump) = (Vec2::ZERO, false);`:
let (mut walk, mut jump, mut sprint) = (Vec2::ZERO, false, 1.);
// In place of `character.walk = way * f64::from(player.speed);`:
character.walk = way * f64::from(player.speed) * sprint;
```

The figure runs by itself when it is fast, because `animator` looks at how its `character` moves. A `character` slides
along walls and climbs slopes and steps. A thing that rolls and falls is a `body` instead: `body = { mass = 20 }`, moved
with `self.physics.push(entity, force)`. Finished ways to move: `move/third-person`, `move/first-person`,
`move/top-down`, `move/platformer`, `move/car`, `move/flight`.

```sh
agentengine run "step 5; hold w; step 40; expect world/player/character/velocity/z > -5; hold shift; step 40; shot; expect world/player/character/velocity/z < -7; release w; release shift; step 30; expect world/player/character/on_ground"
```
