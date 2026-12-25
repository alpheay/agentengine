# How do I make slow motion?

<!-- words: slow motion, slowmo, bullet time, Time.timeScale, timeScale, time_scale, Engine.time_scale, time dilation, SetGlobalTimeDilation, speed of time, hit stop, freeze frame, pause time -->

`fn speed` of the game tells how fast its time goes. The ticks stay the same and only fewer of them come in a second, so
the picture stays smooth, and a replay sees no difference.

```rust
// In `struct State`:
/// Ticks of slow motion that are left.
pub slow: u32,
// In `Ok(Self { .. })` of `new`:
slow: 0,
// In `impl Game for State`:
fn speed(&self) -> f64 {
    if self.slow > 0 { 0.25 } else { 1. }
}
// In `enum Command`:
Slow,
// In `settings`:
settings.bindings.action("slow", ["f", "pad north"]);
// In `controls`:
if input.pressed("slow") {
    send.push(Command::Slow);
}
// In `step`, with the other commands:
Command::Slow => self.slow = 45, // 45 ticks take three seconds now.
// In `step`, after the physics:
self.slow = self.slow.saturating_sub(1);
```

Press F in a jump, with `agentengine run --window`: the player floats. For the short stop of a blow there is
`step.freeze(&mut self.world, 4)`, which holds the world for four ticks while sparks and sounds go on.

```sh
agentengine run "press space; step 8; press f; expect slow == 44; shot; step 44; expect slow == 0"
```
