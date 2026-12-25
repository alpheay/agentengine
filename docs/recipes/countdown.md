# How do I count down from 60 seconds and show it?

<!-- words: timer, countdown, clock, time limit, time left, seconds, stopwatch, deadline, WaitForSeconds, Timer node -->

Time is a number in the state that each step makes smaller by `step.seconds`. So it stands still in a pause, is saved,
and is the same in every replay.

```rust
// In `struct State`:
pub left: f64,
// In `Ok(Self { .. })` of `new`:
left: 60.,
// In `step`, after the physics:
let before = self.left;
self.left = (self.left - step.seconds).max(0.);
if self.left < 10. && self.left.ceil() < before.ceil() {
    step.sound("blip", ()); // Once in each of the last seconds.
}
if self.left == 0. && before > 0. {
    step.log("time is over");
}
// In `ui`:
let left = self.left.ceil() as u32;
ui.anchor(Anchor::Top).id("clock").hud(|ui| ui.heading(format!("{}:{:02}", left / 60, left % 60)));
```

```sh
agentengine run "step 60; expect left == 59 --within 0.01; set left 9.5; step 1; shot; set left 0.5; step 60; expect left == 0"
```
