# agentengine-game

A whole game on top of the engine: the loop, input, pictures, sound, scenes, physics, and the socket for agents. What
a game writes is its state, its commands and one step.

```rust,no_run
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
struct Hop {
    world: World,
    physics: Physics,
}
#[derive(Clone, Reflect)]
enum Command {
    /// To the right and away from the camera, up to 1.
    Walk { x: f32, y: f32 },
}

impl Game for Hop {
    const NAME: &str = "hop";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.bindings.axis("right", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("main")?, physics: Physics::new() }) // assets/scenes/main.toml
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let Vec2 { x, y } = input.vector("right", "ahead");
        send.push(Command::Walk { x, y });
    }
    fn step(&mut self, step: &mut Step<Command>) {
        for Command::Walk { x, y } in step.commands {
            self.world.each::<&mut Character>(|_, hero| hero.walk = Vec3::new(*x, 0., -*y) * 5.);
        }
        step.physics(&mut self.world, &mut self.physics);
    }
    // What is drawn, and what agents may change.
    fn world(&self) -> Option<&World> { Some(&self.world) }
    fn world_mut(&mut self) -> Option<&mut World> { Some(&mut self.world) }
}
fn main() { agentengine_game::run::<Hop>() }
```

`agentengine new NAME` writes such a game with a level, tests and instructions for agents, `--flat` one in two
dimensions. `examples/marble.rs` and `examples/bricks.rs` are games in one file, and
[docs/Interface.md](../../docs/Interface.md) shows the calls that most games need, from settings to tests.

A camera that the mouse turns is a [`View`](src/view.rs) in the state. The window waits for the screen before it reads
the mouse, and each picture shows all of its motion so far, so the view follows the hand and does not tremble.
`cargo run -- --export dist` builds a game for players, without the socket and with all files in one pack: on a Mac an
application, on Windows a program without a console. `icon.png` beside Cargo.toml is its icon. You sign it.

## What a scene file does alone

`describe` has all components, `describe assets` all built-in files, `describe Step` what code calls, `describe keys`.

- `mesh`, `material`, `light`, `sky`, `camera`, flat `shape2`, `sprite`, `text2`, `tilemap`, `light2`, `camera2`. A
  model keeps the materials of its file, with holes and glass.
- `solid = {}` gives a collider in the form of what is drawn. `body`, `character`, `joint` need `step.physics`, flat
  ones `step.physics2`. The log names a line that is missing.
- A `walker` with a goal needs `step.navigate` before that, or `step.navigate2` in a flat world seen from above. It goes
  around whatever is solid, and around bodies that move. `link = { to = [0, 3, -1] }` is a ladder, a jump or a door, and
  `area = { size = [6, 2, 3], cost = 5 }` is mud, or a road below 1, or closed with `inf`.
- `animator = { model = "mannequin", graph = "person" }` moves as the `character` of its entity does. A part with
  `attached.bone = "hand.r"` is held. `emitter.effect = "fire"` burns, in a flat world over all or over a `layer`.
- `sound = { file = "fire", volume = 0.5 }` goes on at its entity, or everywhere if that has no place, as music does.
  `sounds = {}` makes steps, jumps, landings and hits heard, each as loud as it is hard.
- Files are `assets/{scenes,prefabs,effects,animations}/*.toml`, `assets/values.toml`, art below `assets`, `input.toml`
  for keys, and those of `Tuning` values. The running game takes a change of any of them over.

## What agents ask

All verbs of `agentengine-remote`, `ui` and `act`, and: `inspect` (what is visible, where, how much, what hides it, and
what is heard; `at = [x, y]` for one point), `press`, `hold`, `release`, `axis`, `point`, `controls`, `particles`,
`restart`. Views of `shot` and `sheet`: `game`, `game+30` (30 ticks later), `all`, `top`, `front`, … or `eye` and
`target`. Overlays: `names bounds axes physics nav bones lights grid`, flat `cells collision`. In a window F3 shows
them, F8 is slow, F9 stands still, F10 is one tick, F11 the whole screen, F12 a picture. `--help` lists the arguments.

## Invariants

- The state changes only in `step`, by commands. `controls`, `ui` and `draw` borrow it, so a recording holds all. A
  `press` of an agent goes the way of a key. A panic leaves a recording and the state before it in `.x/crash`.
- A picture depends on the state alone, so equal ticks give equal pixels, in a window of any size and without one. The
  test `a_window_shows_what_a_shot_says` reads a real window. Particles also need the way of their emitters, of which
  the last 600 ticks are kept. Sounds, the log and marks are told by a step and are not in the state.
- Limits: walkers in a flat world take no `link`.

## Speed

| Apple M5 Pro, medians from outside, 1280 x 720 | |
| --- | --- |
| `examples/marble.rs` in release: start to the first answer, to the first picture | 9 ms, 86 ms |
| one tick and its picture; ticks per second without pictures | 8.6 ms; 1.7 million |
| a new game in its dev build, 5000 solid boxes and a figure: one tick | 0.65 ms |
| 400 crates in the way of walkers, 4 times a second; when 350 of them come to rest | 0.4 ms; 8.6 ms |
| `agentengine`: edit of a scene file to a picture, in space and flat | 55 ms, 30 ms |
| edit of the code to a picture in the same situation, with build and start | 1.4 s |
