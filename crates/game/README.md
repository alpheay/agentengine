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

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("main")?, physics: Physics::new() }) // assets/scenes/main.toml
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let Vec2 { x, y } = input.vector("a/d", "s/w"); // Or names from `fn settings`, with a stick too.
        send.push(Command::Walk { x, y });
    }
    fn step(&mut self, step: &mut Step<Command>) {
        for Command::Walk { x, y } in step.commands {
            self.world.each::<&mut Character>(|_, hero| hero.walk = Vec3::new(*x, 0., -*y) * 5.);
        }
        step.physics(&mut self.world, &mut self.physics);
    }
    fn world(&self) -> Option<&World> { Some(&self.world) } // What is drawn, and what agents may change.
    fn world_mut(&mut self) -> Option<&mut World> { Some(&mut self.world) }
}
fn main() { agentengine_game::run::<Hop>() }
```

`agentengine new NAME` writes such a game, `--flat` a flat one. [docs/Interface.md](../../docs/Interface.md) has the
rarer calls too. A camera in space is a [`rig`](src/rig.rs) in the scene or a [`View`](src/view.rs) that the game
moves: both follow the hand. `ui.keys()` and `ui.preferences(..)` are a page with settings, `step.keep` is for progress:
[docs/Player.md](../../docs/Player.md). `fn playtest` tells bots what counts: [docs/Playtest.md](../../docs/Playtest.md).
F1 has [sliders](../../docs/Tuning.md) for all values. `cargo run -- --export dist` builds it for players.

## What a scene file does alone

`describe` has all components, `describe assets` all built-in files, `describe Step` what code calls, `describe keys`.

- `mesh`, `material`, `light`, `sky`, `camera`, flat `shape2`, `sprite`, `text2`, `tilemap`, `light2`, `camera2`. A
  model keeps its own materials. `material = "oak"` is `assets/materials/oak.toml`. More than 8 lamps: `sky.lamps`.
- [Surfaces](Surfaces.md): skies, colors, materials, `sway`, `water`. `describe land`: `terrain`, `grass`, `decal`.
- `camera.lens = 35`, in millimetres, or `fov`. `focus = "player"` and `aperture = 2.8` blur the rest. `shot --frame NAME`
  finds a place for it. `rig = { kind = "behind", target = "player" }` follows and stays out of walls, `rig.frame =
  "full"` finds how far away: `describe rig` has all kinds.
- `solid = {}` is a collider in the form of what is drawn. `body`, `character`, `joint` need `step.physics` or `physics2`.
- A `walker` with a goal needs `step.navigate` before that, or `step.navigate2` in a flat world seen from above. It goes
  around whatever is solid, and around bodies that move. `link = { to = [0, 3, -1] }` is a ladder, a jump or a door, and
  `area = { size = [6, 2, 3], cost = 5 }` is mud, or a road below 1, or closed with `inf`. Flat worlds take no `link`.
- `animator = { model = "mannequin", graph = "person" }` moves as the `character` of its entity does, see `describe
  graphs`. [`turns`, `feet`, `build` and `look`](../animation/Moving.md) say where it looks and how it stands, its build
  and colors. A part with `attached.bone = "hand.r"` is held, and `trail = {}` shows its strikes. An `emitter` burns.
- `sound = { file = "fire", volume = 0.5 }` goes on at its entity, or everywhere if that has no place. `sounds = {}` makes
  steps, jumps, landings and hits heard, each as loud as it is hard. `room`, `hearing`, `surface` and `music` let them
  know the place: echoes, walls, steps on wood, layers that follow a fight. [docs/Sound.md](../../docs/Sound.md).
- Files are `assets/{scenes,prefabs,effects,decals,animations}/*.toml`, `assets/values.toml`, art below `assets`,
  `input.toml` for keys, and those of `Tuning` values. The running game takes a change of any of them over.

## What agents ask

All verbs of `agentengine-remote`, `ui` and `act`, `inspect` (what is seen and heard, where; `at = [x, y]` for a point),
`press`, `hold`, `release`, `axis`, `point`, `controls`, `particles`, `player`, `restart`, `marks`, `motion`, `trace`
(why no key works), `film` (or the `last` ticks), `back`, `critic` (`look`: limits of `lookdev.toml`), `drawn`
(triangles, draw calls), `pace` (times of ticks and pictures), `passes` (what a picture is made of, what is wrong;
`Play::measure` is for tests). Views of `shot` and `sheet`: `game`, `game+30`, `all`, `top`, `front`, `orbit`, …, `eye`
and `target` or `frame`, and `effect:fire`, `prefab:coin` alone. Overlays: `names bounds axes physics nav bones lights
grid`, flat `cells collision`. In a window F3 shows them, F8 is slow, F9 stands still, F10 is a tick, F11 full size, F12
a picture.

## Invariants

- The state changes only in `step`, by commands. `controls`, `ui` and `draw` borrow it, so a recording holds all. A
  `press` of an agent goes the way of a key. A panic leaves a recording and the state before it in `.x/crash`.
- A picture depends on the state, and on the settings of the player, who is new without a window. So equal ticks give
  equal pixels, in a window too. Particles also need the way of their emitters, of which 600 ticks are kept. Sounds,
  rumble, the log and marks are told by a step and are in no state. `--no-gpu` draws nothing, and the states are equal.

## Speed

| Apple M5 Pro, medians from outside, 1280 x 720. [`examples/pace.rs`](examples/pace.rs) finds what a change slows | |
| --- | --- |
| `examples/marble.rs` in release: start to the first answer, to the first picture | 9 ms, 86 ms |
| one tick and its picture; ticks per second without pictures | 8.6 ms; 1.7 million |
| a new game in its dev build, 5000 solid boxes and a figure: one tick | 0.65 ms |
| a `rig` between 400 houses: one tick, at most; one picture | 0.03 ms, 0.18 ms; 0.001 ms |
| 400 crates in the way of walkers, 4 times a second; when 350 of them come to rest | 0.4 ms; 8.6 ms |
| `agentengine`: edit to a picture, of a scene file in space and flat, and of the code with build | 55 ms, 30 ms; 1.4 s |
