# How does a day pass, with lamps at night?

<!-- world: space -->
<!-- words: day night cycle, day and night, sun, time of day, clock, directional light, DirectionalLight3D, WorldEnvironment, skybox, lamp, street light, dusk, dawn, hour, sleep, SkyAtmosphere, lighting -->

First `agentengine add light/clock`. The clock belongs to the light of the scene and changes it with the hours; whatever
has a `light` or an `emission` can say how much of it shines `at_night`.

```toml
# In place of the old one, all of it:
[entities.sky]
prefab = "light-day"
clock = { hour = 17.5, minutes = 12 }       # A day takes twelve real minutes, and it begins at half past five.

[entities.lantern]
at = [[1.6, 2.2, 1], [-1.6, 2.2, 1]]
mesh.box.size = [0.25, 0.35, 0.25]
material = { color = "#40240c", emission = "#ffb95e" }
light = { color = "#ffb060", range = 9 }
at_night = { light = 5, glow = 3 }
parts.pole = { at = [0, -1.2, 0], mesh.box.size = [0.08, 2.1, 0.08], material.color = "#40240c" }
```

```rust
// At the top of `src/state.rs`:
use crate::kit::clock::{self, Clock};
// In `enum Command`:
Sleep,
// In `settings`:
settings.bindings.action("sleep", ["z", "pad north"]);
// In `controls`:
if input.pressed("sleep") {
    send.push(Command::Sleep);
}
// In `step`, with the other commands:
Command::Sleep => self.world.each::<&mut Clock>(|_, clock| clock.hour = 6.5),
// In `step`, before the physics:
clock::step(&mut self.world, step);
// In `ui`:
if let Some((_, clock)) = self.world.first::<Clock>() {
    ui.anchor(Anchor::TopRight).id("clock").panel(|ui| ui.label(clock.text()));
}
```

The rules ask the same clock: `clock.dark` is 0 by day and 1 at night, for shops that close and wolves that come.

```sh
agentengine run "set world/sky/clock/hour 21.9; step 60; expect world/sky/clock/dark > 0.9; shot; press z; step 5; expect world/sky/clock/hour < 6.7"
```
