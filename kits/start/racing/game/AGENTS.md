# {{title}}

Karts and cars, one player against seven others: a cup of four tracks in three classes, time trials and practice.
`agentengine help` is one page about the program that builds, runs, inspects and tests it.

| | |
| --- | --- |
| `src/state.rs` | The game: state, commands, keys, and in which order one tick goes |
| `src/race.rs` | One race: the grid, the start, laps, places, the ghost, points, and the help for the player |
| `src/rivals.rs` | What makes persons of the others: mistakes, waiting, catching up, using what they have |
| `src/items.rs` | Coins, turbo, tyre and bubble |
| `src/course.rs` | A track with everything beside it, from the lines of a scene |
| `src/view.rs` | Cameras, lights, shaking, sounds and music of a race |
| `src/signs.rs` | What is drawn over the picture: names, the speed, the box, large words |
| `src/pages.rs` | Garage, result and podium. Title, pause, settings and saves are `system/menus` |
| `src/bots.rs` | How bots drive, for `agentengine playtest` and the tests |
| `assets/rules.toml` | Tracks of the cup, points, coins, drifts, and the three classes with all that makes them hard |

How cars drive is `src/kit/car.rs`, how those of the computer find their way `src/kit/driver.rs`.

## A new track

1. Copy a file of `assets/scenes`, such as `meadow.toml`, and give it a line in `tracks` of `assets/rules.toml`.
2. `way` is the road, piece by piece: `3 straight, right, up, jump, tight left, boost, boxes`. `agentengine describe Track`
   has all words, `describe Course` all that stands `along` it, by the metres from the start.
   `agentengine check` tells when the ends do not meet, and which pieces would join them.
3. `agentengine do "scene NAME; step 300; shot --eye 0,260,40 --target 0,0,-60 --overlay course"` shows it from above with
   the metres on the road.
4. `TRACK=NAME RACES=6 cargo test --release races -- --ignored --nocapture` drives races. A car that is put back is in the
   log with its metre: there something stands in the way, or a curve comes too soon after a jump.
5. The grid is the last 50 m before the line. Water is an entity with the name `sea`: whoever falls in is put back.
6. `par` is a lap for gold in seconds. The `hands` of the same tests tell what a good player drives.

A good one has a long straight for the slipstream, one curve that is long enough for pink sparks, coins off the best
line, and one place that nobody forgets.

## A new driver

Copy a file of `assets/pilots`. `prefab` is any of `agentengine kits vehicle/cars`, or one of `assets/prefabs/race`, which
put something onto a helmet. Another colour takes three lines in a prefab of your own with `extends = "car/kart"`:
`parts.body.look.colors = { "#9587e4" = "#ff8a3c" }` is the kart, and the same for `parts.body.parts.driver` with
`"#dddde9"` the helmet. `cargo test --release fair -- --ignored --nocapture` tells how much faster each of them is
than the others: keep them within two percent.

## What needs no code

The running game reads all of these again, and `agentengine check` tells what is wrong in them.

- **How hard it is**: `skill`, `spread`, `band`, `mistakes` and `help` of each class in `assets/rules.toml`. What a person
  tunes first: `dials.toml`.
- **Light and weather**: `prefab = "light-day"` of a scene, or another of `agentengine kits light`. `grip` and `wet` of a
  course are rain, `kind = "ice"` a frozen lake.
- **Texts and the title page**: `assets/menus.toml`. The race behind the title is its `scene`.

## What needs a little code

- **A new item**: a line in `Item`, its picture in `icon`, how often in `draw`, what it does in `fire`, and when the
  others use it in `rivals::use_items`.
- **Another game**: boats on water, sledges on ice, a chase by night. Change the prefabs of the pilots, `kind` of the
  courses, and the numbers in `race::enter`, where a pilot and a class become a car.
- **More than eight cars**: more files in `assets/pilots` and more `points`. All of them race.

## All is well when

    agentengine check && agentengine test               # half a minute: all tracks, the start, a saved race, the pages
    agentengine run "scene coast; step 600; shot"       # then look at it
    agentengine playtest --scene coast                  # bots: crashes, dead ends, how often who wins
    agentengine critic                                  # what players would criticise
    agentengine motion --check "scene coast; send skip; step 300; axis gas 1; step 120; axis steer 1; step 60"

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, no chance but a `Random` that is part of the state.
- What a player does is a `Command` from `controls` or `ui`. Agents send the same: `send item`, `send go`.
- `f32::sin` differs between computers. `agentengine_game::math::real::sin` does not.
- Pieces from `agentengine add` are in `src/kit`. Look there and in `agentengine kits` before you write one yourself.
- For players: `cargo run -- --export dist`.
