# {{title}}

A race through rings in five places, against three pilots of the computer. `agentengine help` is one page about the
program that builds, runs, inspects and tests it.

| | |
| --- | --- |
| `src/state.rs` | The game: state, commands, keys, and in which order one tick goes |
| `src/race.rs` | One race: how the others fly, rings, near misses, slipstream, laps, places, and the help of the rings |
| `src/course.rs` | A course from the lines of a scene: the way through the points, valley, rocks, and what stands beside it |
| `src/view.rs` | Cameras, the light of the rings, music, signs, large words and the dial |
| `assets/scenes` | The five courses. `valley.toml` tells how one is written |
| `assets/rules.toml` | Speed, boost, and the three classes with all that makes them hard |
| `assets/pilots` | Who flies. One more file is one more ship in the race |
| `assets/menus.toml` | The title, the list of the courses, and all texts of the pages |

How a ship flies is `src/kit/flight.rs`: `agentengine describe flight`. Title, pause, settings and results are
`src/kit/menus.rs`, the signs `src/kit/hud.rs`.

## A new course

1. Copy a file of `assets/scenes`. `points` are the middles of the rings, in metres, and a smooth way leads through all of
   them and back to the first. 90 to 130 metres from one to the next, and curves of 60 metres or more, can be flown with
   a boost.
2. Around it: `valley` cuts a floor into the `terrain`, `rocks` lie anywhere but in the way, and `along` puts prefabs
   beside or into it by the metres from the start. `agentengine describe Course` has all of them.
3. `agentengine run --scene NAME "step 300; shot --eye 0,500,300 --target 0,0,-100 --overlay way"` shows it from above, with
   the metres.
4. Give it a line in `levels` of `assets/menus.toml`, and a picture of it, twice as wide as high:
   `scene NAME; until race/clock > 1; shot assets/sprites/courses/NAME.png --eye X,Y,Z --target X,Y,Z --size 480x240`.
5. `COURSE=NAME cargo test courses -- --ignored --nocapture` races on it in all classes, as a beginner, an average and a
   good player with keys. It tells their places, how far behind the others are, missed rings and crashes. As it is, a
   beginner comes in close behind as a Cadet, a good player wins as a Pilot, and as an Ace only without a mistake.
   Look at `rivals` and `band` in `assets/rules.toml` if that changes.

A thing that moves is a part with `slides = { by = [0, -7, 0], seconds = 4.4 }`, such as in
`assets/prefabs/station/gate.toml`. Leave a way open even while it is closed.

## A new pilot

Copy a file of `assets/pilots`. `prefab` is any of `agentengine kits vehicle/ships`. `skill` is a share of the speed: more
than 0.04 up or down is no race any more. `order = 0` is the player.

In other paints: a file such as `assets/prefabs/blue.toml` with `extends = "ship/fighter"` and
`parts.body.look.colors = { "#bd5c20" = "#3f8ff0" }`, and `prefab = "blue"` for the pilot. `agentengine kits vehicle/ships`
lists the paints. The colours of the rings are in `src/view.rs`, those of the pages come from `style` in `assets/menus.toml`.

## What needs a little code

- **More to do than to arrive**: rings that count points, something to pick up, something to shoot at. `Race::feel` hears of
  every ring and every blow, and `flight::step` has more of them.
- **A drone in a town, a boat, a dragon**: `kind = "drone"` of `flight`, other prefabs for the pilots, and other scenes.

## All is well when

    agentengine check && agentengine test               # a minute: every course is flown, a saved race, the pages
    agentengine run "scene belt; until race/clock > 1; step 60; shot"
    agentengine playtest --scene station                # bots: crashes, dead ends, how often who wins
    agentengine critic                                  # what players would criticise
    agentengine motion --check "scene valley; until race/clock > 1; axis steer 1; step 60; axis steer 0; step 60"

`set world/juno/flyer/way 800; set world/juno/flyer/stuck 9` puts the player 800 metres behind the start, to look at a place.

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, and no chance but a `Random` that is part of the state.
- What a player does is a `Command` from `controls` or `ui`. Agents send the same: `send {class: 2}`.
- `f32::sin` differs between computers. `agentengine_game::math::real::sin` does not.
- Pieces from `agentengine add` are in `src/kit`. Look there and in `agentengine kits` before you write one yourself.
- For players: `cargo run -- --export dist`.
