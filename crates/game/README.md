# agentengine-game

A whole game on top of the engine: the loop, input, pictures, sound, scenes, physics, and the socket for agents.
What a game writes is its state, its commands and one step.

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
    Jump,
}

impl Game for Hop {
    const NAME: &str = "hop";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
        keys.action("jump", ["space", "pad south"]);
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("main")?, physics: Physics::new() }) // assets/scenes/main.toml
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let Vec2 { x, y } = input.vector("right", "ahead");
        send.push(Command::Walk { x, y });
        if input.pressed("jump") {
            send.push(Command::Jump);
        }
    }
    fn step(&mut self, step: &mut Step<Command>) {
        self.world.each::<&mut Character>(|_, hero| {
            for command in step.commands {
                match command {
                    Command::Walk { x, y } => hero.walk = Vec3::new(*x, 0., -*y) * 5.,
                    Command::Jump => hero.jump = 5.,
                }
            }
        });
        step.physics(&mut self.world, &mut self.physics);
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

fn main() {
    agentengine_game::run::<Hop>();
}
```

`agentengine new NAME` writes such a game with a level, a test and instructions for agents; `--flat` one in two
dimensions. `examples/marble.rs` and `examples/bricks.rs` are games in one file, without any other. `ui` describes
panels and buttons, `draw` adds to a picture. A test plays as a player does: `Play::<Hop>::new(1)?.press("jump").step(20)`.

## What a scene file does alone

`describe` has every component, `describe assets` every built-in texture, tile, model, sound and effect.

- `mesh`, `material`, `light`, `sky`, `camera`; flat `shape2`, `sprite`, `text2`, `tilemap`, `light2`, `camera2`.
- `solid = {}` gives a collider in the form of what is drawn. `body`, `character`, `joint` need `step.physics`, flat
  ones `step.physics2`. A `walker` with a goal needs `step.navigate` before it: the ground is made of all that stands
  still, or of the tiles without the tag `solid`. The log names the line that is missing.
- `animator = { model = "mannequin", graph = "person" }` follows the `character` of its entity. `emitter` shows an effect.
- Files: `assets/{scenes,prefabs,effects,animations}/*.toml`, `values.toml`, art anywhere below `assets`, `input.toml`
  for keys, and TOML files of `Tuning` values. The running game takes a change of any of them over.

## What agents ask

All verbs of `agentengine-remote`, `ui` and `act`, and: `inspect` (what is visible, where, how much, what hides it;
`at = [x, y]` for one point), `press`, `hold`, `release`, `axis`, `point`, `controls`, `particles`, `restart`.
Views of `shot` and `sheet`: `game`, `game+30` (30 ticks later), `all`, `top`, `front`, … or `eye` and `target`.
Overlays: `names bounds axes physics nav bones lights grid`, flat `cells collision`. Often guessed wrong: `step` takes
`count`, `shot` takes `file`, `state` takes `paths`.

In a window F3 shows overlays, F8 is slow, F9 stands still, F10 is one tick, F11 the whole screen, F12 a picture.
`--help` lists the arguments. A panic leaves a recording and the state before it in `.x/crash`.

## Invariants

- The state changes only in `step`, by commands. `controls`, `ui` and `draw` borrow it, so a recording holds all.
- A picture depends on the state alone. With and without a window it is the same, and equal ticks give equal pixels.
  Particles also need the way of their emitters; the last 600 ticks of it are kept.
- An agent's `press` goes the way of a key: `controls`, a command, the step.
- Sounds, the log and marks are told by a step and are not in the state. A recording that is checked is silent.
- Nothing waits for the socket. A held game sleeps, and an answer takes no longer than its work.
- `--no-default-features` has no socket. `packaged` has none either, reads `assets.pack` and saves for the player.

Limits: particles of a flat game are over all sprites and none are over a scene in space. Figures with glass or
cut-out materials take the renderer's own shader, without the sky's sun. Flat walkers know tile maps, no other colliders.

## Speed

