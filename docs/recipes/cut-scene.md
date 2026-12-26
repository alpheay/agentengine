# How do I make a cut scene?

<!-- world: space -->
<!-- words: cutscene, cinematic, Timeline, PlayableDirector, AnimationPlayer, Sequencer, Level Sequence, letterbox, camera cut, camera angle, close-up, framing, rule of thirds, focal length, lens, field of view, shot composition, CinemachineFramingTransposer, group composer, intro, blend camera, virtual camera, story scene, black bars, skip -->

Each view is a camera of the scene, and `step.camera(.., camera, seconds)` moves the picture to it. A number in the
state says how long the scene runs already, and what is due at which tick stands in one `match`. A `lens` is in
millimetres: 24 shows much, 35 somebody and the place, 50 is calm, 85 is for a face. `frame` finds how far away the
camera has to be for as much of its target: `close`, `medium`, `full` or `wide`.

```toml
[entities.view-coin]
camera.lens = 50
rig = { kind = "orbit", target = "coin-2", frame = "wide", spin = 12 }

[entities.view-friend]
camera.lens = 35
rig = { kind = "behind", target = "friend", frame = { size = "full", thirds = "left" } }
```

```rust
// In `struct State`:
/// Ticks since the cut scene began, or `None` when none runs.
pub film: Option<u32>,
// In `Ok(Self { .. })` of `new`:
film: Some(0),
// In `controls`:
if self.film.is_some() {
    // Any of them skips it. Nothing else counts meanwhile.
    send.clear();
    send.extend(["space", "escape", "mouse left"].iter().any(|key| input.pressed(key)).then_some(Command::Skip));
}
// In `enum Command`:
Skip,
// In `step`, with the other commands:
Command::Skip => self.film = self.film.map(|_| 420),
// In `step`, before the physics:
if let Some(tick) = &mut self.film {
    let (view, seconds) = match *tick {
        0 => ("view-coin", 0.),
        180 => ("view-friend", 1.5),
        420 => ("camera", 1.),
        _ => ("", 0.),
    };
    if let Some(camera) = self.world.find(view) {
        step.camera(&mut self.world, camera, seconds);
    }
    self.film = Some(*tick + 1).filter(|tick| *tick <= 420);
}
// In place of `let coins = self.coins();`:
if self.film.is_some() {
    return;
}
let coins = self.coins();
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    let Some(tick) = self.film else { return };
    let bar = Vec2::new(frame.size.x, 90.);
    frame.rect(Rect2::new(Vec2::ZERO, bar), Color::BLACK);
    frame.rect(Rect2::new(Vec2::new(0., frame.size.y - 90.), bar), Color::BLACK);
    let text = if tick < 180 { "Somewhere above lies a coin." } else { "And somebody is on his way to it." };
    frame.text(text, Vec2::new(80., frame.size.y - 60.), 30., Color::WHITE);
}
```

The camera turns around the coin, flies to the friend, and back behind the player. Space skips it. `agentengine shot
--view view-friend` shows what a camera would see before it has its turn.

A camera that stands still needs a place. `agentengine shot --frame friend --size close --thirds right` looks for one
from which nothing hides him, takes the picture, and prints the `camera` and the `transform` of it for an entity of the
scene. They give the same picture again, bit for bit.

```sh
agentengine run "step 90; shot; expect film > 80; until film == null --max 600; step 70; expect world/camera/camera/priority > 0"
agentengine run "step 20; press space; step 5; expect film == null"
```
