# Agent Engine

A game engine in Rust that is made for coding agents. One command builds a game, plays it to a point, tells
what happened and takes a picture. Everything in a running game can be read, changed, repeated and undone
as text, without a window.

| [![Ember](docs/ember.jpg)](games/ember) | [![Lantern](docs/lantern.jpg)](games/lantern) | [![Skirmish](docs/skirmish.jpg)](games/skirmish) |
|---|---|---|

Agents made these three with nothing but the documentation: an [arena in 3D](games/ember), a
[platformer in pixels](games/lantern) and a [board with cards](games/skirmish). They are in this repository, with their
tests, to play and to look things up in.

```sh
cargo install --git https://github.com/alpheay/agentengine agentengine-cli   # from a checkout: --path crates/cli
agentengine new hike          # or --flat for two dimensions
cd hike
agentengine run "send walk x=0 y=1 --for 60; step 60; state world/player/transform; shot"
```

You get a small game with a level, a figure that walks and jumps, somebody who follows it, coins, a counter,
tests and instructions for agents. Change a scene file and look again, or change the code and go on from the
same moment:

```sh
agentengine do "reload; scene main; step 5; shot"        # 0.1 s after an edit of a file
agentengine restart "step 60; shot"                      # 1.5 s after an edit of the code
agentengine try "send jump; step 30; shot"               # tells what changed, then takes it back
agentengine test                                         # tests, scripts and recordings
```

`agentengine help` is one page with all of it, and `agentengine mcp` offers the same as tools.
The times are from an Apple M5 Pro. The first build of a game takes half a minute there, and longer while other
programs are busy.

It runs on macOS (Metal) and Windows (Direct3D 12). It is young: the interfaces change, it is not on crates.io, and
most of the newer parts have only been compiled for Windows. [ROADMAP.md](ROADMAP.md) says what is missing.

## Why agents get along with it

- **One round is one call.** Build, run, act, read values, take pictures. Answers are short.
- **It explains itself.** `describe` knows every component, command and built-in asset. An error names the file, the
  line, the cause, the closest name that exists, and what to do.
- **Nothing is hidden.** Every value has a path such as `world/player/health`: also contacts, animations, paths of
  walkers and widgets. `inspect` tells what is visible in a picture, and overlays draw what is not.
- **The same input gives the same game.** It runs in fixed steps, so a recording is a test and a bug is a file. A saved
  moment goes on exactly as it would have.
- **A lot needs no code.** Scenes are TOML files with figures, physics, navigation, light and effects. Textures, tiles,
  a mannequin, sounds and effects are built in, so a game looks like something before anybody has drawn for it.
- **Edits show at once.** Scenes, art, effects, shaders and tables reload in the running game. A bad edit keeps
  the last good version.
- **It feels right in the hand.** The window reads the mouse as late as it can, and a view turns evenly on every
  screen, between the steps of the game too.
- **Players get none of it.** The build for players has no socket and nothing that listens.

## What is in it

| | |
|---|---|
| **The game** | |
| [`agentengine-cli`](crates/cli) | `agentengine`: make, build, play, inspect, record and test games. MCP server. Templates |
| [`agentengine-game`](crates/game) | The loop, input, scenes, pictures, sound and saves around the state of a game |
| [`agentengine`](crates/agentengine) | All libraries under one name, for a program with a loop of its own |
| **State**, the same on every computer | |
| [`agentengine-world`](crates/world) | Entities and components |
| [`agentengine-reflect`](crates/reflect) | A derive that gives data paths, saves, hashes and descriptions |
| [`agentengine-scene`](crates/scene) | Scenes and prefabs as text, checked and reloaded |
| [`agentengine-physics`](crates/physics) | Bodies, joints, characters, rays, in space and in the plane |
| [`agentengine-nav`](crates/nav) | Meshes and grids to walk on, paths, crowds |
| [`agentengine-animation`](crates/animation) | Skeletons, blending, layers, inverse kinematics, a mannequin |
| [`agentengine-sim`](crates/sim) | Fixed steps, commands, recordings, a worker thread, snapshots |
| [`agentengine-core`](crates/core) | Maths with the same bits everywhere, jobs, faults, data tables |
| **Picture and sound** | |
| [`agentengine-render`](crates/render) | Scenes, materials, figures, sun and lamps with shadows, fog, sky, reflections, assemblies |
| [`agentengine-sprite`](crates/sprite) | Sprites, tile maps, shapes, cameras and light for flat games. Tiled and Aseprite files |
| [`agentengine-particles`](crates/particles) | Effects as text, simulated on the graphics card. Sixteen to begin with |
| [`agentengine-ui`](crates/ui) | Menus, lists, text fields and dialogs for mouse, keyboard and gamepad |
| [`agentengine-canvas`](crates/canvas) | Shapes and shaped text |
| [`agentengine-audio`](crates/audio) | 256 voices in space, buses, filters, streamed music |
| [`agentengine-gpu`](crates/gpu) | Device, frame graph, WGSL with includes, pipelines made before play |
| **Around it** | |
| [`agentengine-assets`](crates/assets) | Reads and packs images, sounds, glTF models and fonts |
| [`agentengine-platform`](crates/platform) | Window, keyboard, mouse, gamepads, clipboard, player folders |
| [`agentengine-remote`](crates/remote) | The socket of a running game, and its client |
| [`agentengine-testkit`](crates/testkit) | Picture comparison, contact sheets, tests in a process of their own |

[docs/Interface.md](docs/Interface.md) shows the calls of a game in one program. [docs/Design.md](docs/Design.md) tells
how the pieces fit together.

## Look around

Install Rust with [rustup](https://rustup.rs), and on a Mac the command line tools (`xcode-select --install`).

```sh
cargo run --release -p ember                                      # or lantern, or skirmish
cargo run --release -p agentengine-game --example marble          # a game in space in one file, without assets
cargo run --release -p agentengine-game --example bricks          # a flat one
cargo run --release -p agentengine-render --example ship          # 124,005 parts, with frame times
cargo test --workspace
```

## Contribute

Pull requests are welcome. [AGENTS.md](AGENTS.md) has the rules, for people as well as for agents.
Unless you state otherwise, what you submit for inclusion is licensed as below, without further terms.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you prefer. Parts are adapted from Godot Engine
and other projects under their own terms, see [THIRD-PARTY.md](THIRD-PARTY.md).
