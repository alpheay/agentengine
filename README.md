# Agent Engine

A game engine in Rust for desktop games, built so that coding agents can work on them: an agent can
run the game without a window, read and change its state, step it tick by tick, look at pictures of
it, and prove that a change did not alter the behaviour.

![Four views of one scene, drawn without a window](docs/turntable.png)

It is young. The interfaces change, it is not on crates.io, and it runs on macOS (Metal) and
Windows (Direct3D 12) only. [ROADMAP.md](ROADMAP.md) says what is missing, such as physics and
skeletal animation.

## Why agents get along with it

- **Everything runs without a window.** Tests draw real pictures on the graphics card and compare them.
- **The simulation is deterministic.** It runs in fixed steps, records its commands, and plays them back
  to the same hash. When two runs differ, the engine finds the first tick where they do.
- **A running game answers questions.** A local socket gives the state, changes it, holds and steps the
  world, sends input, takes pictures and reports frame times. A build for players leaves it out.
- **Errors say what to do.** A `Fault` has a file, a line, a cause and a fix.
- **Edits show at once.** Shaders, data tables and assets reload in the running game, and a bad edit
  keeps the last good version.

## What is in it

| Crate | What it does |
|---|---|
| [`agentengine`](crates/agentengine) | All of the below under one name |
| [`agentengine-core`](crates/core) | Maths with the same bits on every computer, jobs, faults, data tables |
| [`agentengine-sim`](crates/sim) | Fixed steps, commands, replays, state hashes, a worker thread, snapshots |
| [`agentengine-gpu`](crates/gpu) | Device, frame graph, WGSL with includes, pipelines made before play, GPU timings |
| [`agentengine-render`](crates/render) | Scenes, materials, sun shadows, lights, fog, sky, reflections, lens, assemblies of 200,000 parts |
| [`agentengine-canvas`](crates/canvas) | 2D shapes and shaped text |
| [`agentengine-audio`](crates/audio) | 256 voices in 3D, buses, filters, streamed music in step |
| [`agentengine-platform`](crates/platform) | Window, keyboard, mouse, gamepads, clipboard, player folders |
| [`agentengine-assets`](crates/assets) | Cooks images, sounds, models and fonts, packs them, reloads them |
| [`agentengine-remote`](crates/remote) | The socket for agents, and its client |
| [`agentengine-testkit`](crates/testkit) | Picture comparison, contact sheets, tests in a process of their own |

## Try it

Install Rust with [rustup](https://rustup.rs), and on a Mac the command line tools (`xcode-select --install`).

```sh
cargo run --release -p agentengine --example turntable         # the picture above
cargo run --release -p agentengine-render --example ship       # 124,005 parts, with frame times
cargo test --workspace
```

## Use it in a game

Until there are releases, add it as a submodule or as a dependency on a commit:

```toml
[dependencies]
agentengine = { git = "https://github.com/alpheay/agentengine", rev = "..." }

# Cargo reads patches only from the workspace that is built, so repeat the one of the engine.
[patch.crates-io]
freetype-sys = { git = "https://github.com/alpheay/agentengine", rev = "..." }
```

[crates/agentengine/README.md](crates/agentengine/README.md) shows a first simulation and a first picture.

## Contribute

Pull requests are welcome. [AGENTS.md](AGENTS.md) has the rules, for people as well as for agents.
Unless you state otherwise, what you submit for inclusion is licensed as below, without further terms.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you prefer. Parts are adapted from Godot Engine
and other projects under their own terms, see [THIRD-PARTY.md](THIRD-PARTY.md).
