# How do I go to the next level, with a fade?

<!-- world: flat -->
<!-- words: next level, change scene, load scene, SceneManager.LoadScene, change_scene_to_file, OpenLevel, level, scene, transition, fade, exit, goal, door, portal, loading, fade to black, between scenes, fade out -->

First `agentengine add feel/transition`. Each level is a scene file, and the state knows which one is open. When the
picture is covered, make a new world from the next file; what is not in `world` stays, such as the coins.

```toml
[entities.exit]
at = [7, 3]
shape2 = { form.rect = { size = [1, 2], corner = 0.3 }, fill = "#4b2e83" }
# In `assets/scenes/cellar.toml`:
[entities.camera]
at = [8, 5]
camera2 = { height = 10, background = "#241f31" }
[entities.floor]
at = [8, 0.5]
shape2 = { form.rect.size = [16, 1], fill = "#5e5c64" }
solid = {}
[entities.coin]
prefab = "coin"
at = [12, 1.6]
[entities.player]
at = [3, 2]
character2 = {}
shape2 = { form.capsule = { radius = 0.36, height = 0.96 }, fill = "#e8574a" }
solid = {}
player = { speed = 7, jump = 3.3 }
```

```rust
// At the top of `src/state.rs`:
use crate::kit::transition::{Cover, Transition};
const LEVELS: [&str; 2] = ["main", "cellar"];
// In `struct State`:
pub level: usize,
pub transition: Transition,
// In `Ok(Self { .. })` of `new`:
level: 0, transition: Transition::new(Cover::Circle),
// In `step`, after the physics:
let place = |name: &str| self.world.find(name).and_then(|who| self.world.get::<Transform2>(who)).map(|it| it.position);
if place("player").zip(place("exit")).is_some_and(|(a, b)| a.distance_to(b) < 1.) && !self.transition.is_running() {
    self.transition.start();
}
if self.transition.step(step.seconds) {
    self.level = (self.level + 1) % LEVELS.len();
    let mut world = step.start(0, None).world();
    if step.load_scene(&mut world, LEVELS[self.level]) {
        (self.world, self.physics) = (world, Physics2::new());
        step.cut_all(); // Nobody flies from his place in the old level to that in the new one.
    }
}
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    let at = self.world.find("player").and_then(|player| frame.at(frame.place2(player).position));
    self.transition.draw_around(frame, at);
}
```

At the dark door a circle closes around the player and opens in the cellar.

What all levels share, such as the camera and the lights, goes into a scene of its own, `assets/scenes/common.toml`, and
each level begins with `include = ["common"]`. If the camera there follows `player`, who stands only in the levels, write
`needs = ["player"]` at the top of `common.toml`, or `agentengine check` asks who that is.

```sh
agentengine run "hold d; until level == 1 --max 200; release d; step 90; expect world/floor/shape2 there; expect world/exit gone; shot"
```
