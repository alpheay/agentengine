# How do I show hearts, points, a clock and messages over the game?

<!-- world: flat -->
<!-- words: HUD, heads up display, score, points, lives, hearts, ammo, stamina bar, timer, clock, message, toast, notification, subtitles, combo, objective marker, compass, overlay, CanvasLayer, Canvas, UMG, show on screen -->

First `agentengine add ui/hud`. In each step the game names what there is, and the piece draws it, lets numbers count up
and hearts shake, and takes away what is not named any more. `assets/hud.toml` has the places and colours.

```rust
// At the top of `src/state.rs`:
use crate::kit::hud::Hud;
// In `struct State`:
pub hud: Hud,
pub hearts: f32,
// In `Ok(Self { .. })` of `new`:
hud: Hud::default(),
hearts: 3.,
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    self.hud.draw(frame);
}
// In `step`, after the physics:
self.hud.step(step.seconds);
self.hud.hearts(self.hearts, 3.);
self.hud.score(self.taken as f64 * 100.);
self.hud.clock(step.tick.0 as f64 * step.seconds);
// In place of `step.log(json!({"coins": self.taken}));`:
self.hud.say("coin", &format!("{} of 6 coins", self.taken));
// In place of `step.log("fell");`:
self.hearts -= 1.;
self.hud.hurt(0.5, None); // The edges of the picture turn red.
// In place of `ui.anchor(Anchor::TopLeft).id("coins").panel(|ui| {`:
// The hearts are there now.
```

A coin gives a hundred points and a message, and the water takes a heart. `agentengine kits ui/hud` has the rest: bars,
shots, a boss, a map, a compass, marks for the next goal, subtitles and hints with the right keys.

```sh
agentengine run "hold d; until taken == 1 --max 200; step 12; shot; release d; expect hearts == 3; set world/player/transform2/position [16, 5]; step 90; expect hearts == 2"
```
