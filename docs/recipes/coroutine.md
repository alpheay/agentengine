# How do I do one thing after another, as in a coroutine?

<!-- words: coroutine, yield, WaitForSeconds, StartCoroutine, await, async, sequence, steps, script, one after another, Sequencer, delay, latent, timeline, then -->

Nothing waits inside of `step`: it computes one tick and returns. So keep how far the sequence is in the state, and look
each time what is due; it then goes on after a pause, a saved game and a replay.

```rust
// In `struct State`:
/// Ticks since the sequence began, or `None` when nothing runs.
pub scene: Option<u32>,
// In `Ok(Self { .. })` of `new`:
scene: Some(0),
// In `step`, after the physics:
if let Some(at) = self.scene {
    self.scene = if at < 180 { Some(at + 1) } else { None };
    match at {
        0 => step.sound("thud", ()).pitch = 0.8,
        60 => step.shake(&mut self.world, 0.6, ()),
        61..=119 if at % 10 == 0 => {
            step.spawn(&mut self.world, "crate", "falling", Vec2::new(6. + (at - 60) as f32 / 10., 13.));
        }
        180 => step.log("the sequence is over"),
        _ => {}
    }
}
```

After one second the picture shakes, five crates rain down, and after three the sequence is over. For turns of a board
game `feel/queue` shows one thing after another.

```sh
agentengine run "step 60; expect world/falling gone; step 60; expect world/falling-5 there; shot; until scene == null --max 70"
```
