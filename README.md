# Agent Engine

A game engine in Rust that is made for coding agents. One command builds a game, plays it to a point, tells
what happened and takes a picture. Everything in a running game can be read, changed, repeated and undone
as text, without a window.

| [![A shooter](kits/start/shooter/picture.jpg)](kits/start/shooter) | [![A fight in a keep](kits/start/action/picture.jpg)](kits/start/action) | [![A pixel adventure](kits/start/adventure/picture.jpg)](kits/start/adventure) |
|---|---|---|
| [![Tactics](kits/start/tactics/picture.jpg)](kits/start/tactics) | [![Racing](kits/start/racing/picture.jpg)](kits/start/racing) | [![Flying](kits/start/flight/picture.jpg)](kits/start/flight) |
| [![Islands](kits/start/islands/picture.jpg)](kits/start/islands) | [![Cards](kits/start/cards/picture.jpg)](kits/start/cards) | [![A puzzle](kits/start/puzzle/picture.jpg)](kits/start/puzzle) |
| [![A platformer](kits/start/platformer/picture.jpg)](kits/start/platformer) | [![Seen from above](kits/start/top-down/picture.jpg)](kits/start/top-down) | [![An endless runner](kits/start/runner/picture.jpg)](kits/start/runner) |

These are starting points: `agentengine new hold --start action` gives you the whole game, with its levels, its tests and
instructions for the agent that changes it. All are built from the finished pieces in [`kits`](kits), and so can yours be.
Three smaller games show what agents made with nothing but the documentation: an [arena in 3D](games/ember), a
[platformer in pixels](games/lantern) and a [board with cards](games/skirmish).

```sh
cargo install --git https://github.com/alpheay/agentengine agentengine-cli   # from a checkout: --path crates/cli
agentengine kits start        # whole small games to begin with, from the title to the end: `new hike --start racing`
agentengine new hike          # or a bare one, --flat in two dimensions: a level, a figure, coins, a counter, tests
cd hike
agentengine run "send walk x=0 y=1 --for 60; step 60; state world/player/transform; shot"
```

Then, in the order in which a game needs them:

```sh
agentengine kits sword fight                             # finished pieces: look here before you make something yourself
agentengine add transition                               # copies one into the game, to change, and tells how to use it
agentengine recipes a door needs a key                   # how something is done, with the lines to copy
agentengine do "reload; scene main; step 5; shot"        # 0.1 s after an edit of a file
agentengine restart "step 60; shot"                      # 1.5 s after an edit of the code, from the same moment on
agentengine try "send jump; step 30; shot"               # tells what changed, then takes it back
agentengine critic                                       # plays it, and tells what players would criticise
agentengine motion "send jump; step 90" --plot           # stutter, sliding feet, late answers: no picture shows them
agentengine playtest                                     # bots play it: crashes, traps, dead ends, how hard it is
agentengine tune                                         # sliders in the window for the values that a person decides
agentengine test                                         # tests, scripts and recordings
```

`agentengine help` is one page with all of it. An agent that starts in the folder of a game finds the same as tools:
`new` writes the files for MCP that Claude Code, Codex and Cursor read there.
The times are from an Apple M5 Pro with nothing else to do. The first game on a computer takes half a minute to build
there, and up to ten minutes where others build too, so `new` begins with it at once in the background. The next game,
which begins with a copy of that, takes some seconds.

It runs on macOS (Metal) and Windows (Direct3D 12). It is young: the interfaces change, it is not on crates.io, and
most of the newer parts have never run on Windows, see [docs/Windows.md](docs/Windows.md). [ROADMAP.md](ROADMAP.md) says
what is missing.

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
- **It is played before you play it.** Bots play hours of a game in half a minute, and bring back a script for each
  crash and each place without a way out.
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
| [`agentengine-land`](crates/land) | Terrain, forests, meadows and decals from a few numbers |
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
| [`agentengine-audio`](crates/audio) | 256 voices in space, rooms with an echo, walls, buses, filters, music in layers |
| [`agentengine-gpu`](crates/gpu) | Device, frame graph, WGSL with includes, pipelines made before play |
| **Around it** | |
| [`kits`](kits) | Finished pieces that `agentengine add` copies into a game, and the game that shows them |
| [`docs/recipes`](docs/recipes) | Answers for `agentengine recipes`, each built and played by a test |
| [`agentengine-assets`](crates/assets) | Reads and packs images, sounds, glTF models and fonts |
| [`agentengine-platform`](crates/platform) | Window, keyboard, mouse, gamepads and their rumble, clipboard, player folders |
| [`agentengine-remote`](crates/remote) | The socket of a running game, and its client |
| [`agentengine-testkit`](crates/testkit) | Picture comparison, contact sheets, tests in a process of their own |

[docs/Interface.md](docs/Interface.md) shows the calls of a game in one program, [docs/Sound.md](docs/Sound.md) rooms,
walls and music, [docs/Player.md](docs/Player.md) settings, keys and progress, [docs/Tuning.md](docs/Tuning.md) the
panel with sliders over a running game, and [docs/Playtest.md](docs/Playtest.md) how bots play it.
[docs/Design.md](docs/Design.md) tells how the pieces fit together.

## Look around

Install Rust with [rustup](https://rustup.rs), and on a Mac the command line tools (`xcode-select --install`).

```sh
cargo run --release -p ember                                      # or lantern, or skirmish
cargo run --release -p valley                                     # a walk through four lands, all of them text
cargo run --release -p agentengine-game --example marble          # a game in space in one file, without assets
cargo run --release -p agentengine-game --example bricks          # a flat one
cargo run --release -p agentengine-game --example yard            # seen from above, with a goal for the bots
cargo run --release -p agentengine-render --example ship          # 124,005 parts, with frame times
cargo test --workspace
```

## Contribute

Pull requests are welcome. [AGENTS.md](AGENTS.md) has the rules, for people as well as for agents.
Unless you state otherwise, what you submit for inclusion is licensed as below, without further terms.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you prefer. Parts are adapted from Godot Engine
and other projects under their own terms, see [THIRD-PARTY.md](THIRD-PARTY.md).
