# Agent Engine

A game engine in Rust that is made for coding agents. One command builds a game, plays it to a point, tells
what happened and takes a picture. Everything in a running game can be read, changed, repeated and undone
as text, without a window.

| [![A shooter](kits/start/shooter/picture.jpg)](kits/start/shooter) | [![A fight in a keep](kits/start/action/picture.jpg)](kits/start/action) | [![A pixel adventure](kits/start/adventure/picture.jpg)](kits/start/adventure) |
|---|---|---|
| [![Tactics](kits/start/tactics/picture.jpg)](kits/start/tactics) | [![Racing](kits/start/racing/picture.jpg)](kits/start/racing) | [![Flying](kits/start/flight/picture.jpg)](kits/start/flight) |
| [![Islands](kits/start/islands/picture.jpg)](kits/start/islands) | [![Cards](kits/start/cards/picture.jpg)](kits/start/cards) | [![A puzzle](kits/start/puzzle/picture.jpg)](kits/start/puzzle) |
| [![A platformer](kits/start/platformer/picture.jpg)](kits/start/platformer) | [![Seen from above](kits/start/top-down/picture.jpg)](kits/start/top-down) | [![An endless runner](kits/start/runner/picture.jpg)](kits/start/runner) |

These are starting points: whole small games with levels, sounds, an end and tests, made of the finished pieces in
[`kits`](kits). Three smaller games show what agents made with nothing but the documentation: an [arena in 3D](games/ember),
a [platformer in pixels](games/lantern) and a [board with cards](games/skirmish).

## Begin

Install Rust with [rustup](https://rustup.rs), and on a Mac the command line tools (`xcode-select --install`).

```sh
cargo install --git https://github.com/alpheay/agentengine agentengine-cli   # from a checkout: --path crates/cli
agentengine kits start                       # the games above, one line each
agentengine new hold --start action          # one of them, or a bare game: `new hike`, `new hike --flat`
cd hold
agentengine run "step 60; shot"              # builds it, plays a second of it, and prints the path of a picture
```

**Then read `AGENTS.md` of the new game.** It is the one page to begin with: where everything is, how a
round goes, the lines that almost every game needs, and which command answers which question. An agent that starts in that
folder has it before it, with the same commands as tools (MCP).

The first game on a computer takes half a minute to build on an Apple M5 Pro with nothing else to do, and up to ten
minutes where others build too, so `new` begins with it at once in the background. The next one begins with a copy of
that and takes some seconds, an edit of the code 1.5 s, an edit of a scene 0.1 s.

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

[docs/Design.md](docs/Design.md) tells how it is made, and lists the crates. Pages for later:
[calls in one program](docs/Interface.md), [sound](docs/Sound.md), [settings, keys and progress](docs/Player.md),
[sliders](docs/Tuning.md), [bots](docs/Playtest.md).

## Look around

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
