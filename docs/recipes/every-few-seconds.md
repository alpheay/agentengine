# How do I do something every two seconds, or once after a delay?

<!-- words: timer, interval, repeat, delay, after, wait, spawner, cooldown, InvokeRepeating, Invoke, Timer, timeout, SetTimer, every, seconds, later, schedule -->

There are 60 steps in a second, and `step.tick` counts them. For something that happens once, keep in the state how many
ticks are left.

```rust
// In `struct State`:
/// Ticks until the lid opens. 0 is never.
pub lid: u32,
// In `Ok(Self { .. })` of `new`:
lid: 90,
// In `step`, after the physics:
if step.tick.0.is_multiple_of(120) {
    step.spawn(&mut self.world, "crate", "falling", Vec2::new(9., 14.)); // Every two seconds.
}
if self.lid > 0 {
    self.lid -= 1;
    if self.lid == 0 {
        step.sound("power", ()); // Once, after a second and a half.
        step.log("the lid opens");
    }
}
```

A new crate falls down every two seconds. For a cooldown it is the same: set the number when it is used, and use it only
at 0.

```sh
agentengine run "step 118; expect world/falling gone; step 122; expect world/falling-2 there; expect lid == 0; shot"
```
