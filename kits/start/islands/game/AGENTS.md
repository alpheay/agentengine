# The map of this game

A small robot jumps from island to island in the sky, past bees, saws and balls on chains, and looks for three stars on
each. `agentengine help` is one page about the program that builds, runs, inspects and tests it.

| | |
| --- | --- |
| `assets/scenes/` | An island is a file: `meadow`, `dunes`, `peak`, `fair`, and `title` behind the title page |
| `assets/prefabs/islands/` | The hero, cameras, bees, flags, clouds: everything that a scene names |
| `src/state.rs` | The game: commands, keys, the order of a tick, coins and hearts, the end, the run against the clock |
| `src/foes.rs` | Bees and crabs: `foe = { to, speed, hunts }`, and what happens when one jumps on them |
| `src/places.rs` | `tip`: a key and what it does. `aside`: a stretch seen from the side. `above`: the camera goes up while the ground hides the hero |
| `src/show.rs` | Effects, sounds, faces, the shadow below the hero, and the signs over the game |
| `src/bots.rs` | Somebody who follows the `guide` of an island, for the tests and `agentengine playtest` |
| `src/kit/platforms.rs` | `island`, `glides`, `falls`, `springs`, `swings`, `prize`, `flag`, `jumper`. A piece, like all of `src/kit` |

## A new island

1. Copy the scene that is most like it, such as `assets/scenes/meadow.toml`. An island has two maps of the same size: in
   `rows` a number is ground, so many metres high up to 9, `^` is a slope that rises by one, and `.` is a hole. In
   `things` a letter stands on that cell, and over a hole as high as the ground next to it. A cell is 2 x 2 metres, the
   far end is above. Column 0 of the last row is at `[1, 0, -1]`: the hero in column 11 of it is `at = [23, 0.1, -1]`.
2. Always there are `c` coin, `*` star, `h` heart, `s` spring, `x` spikes and `o` saw. Other letters are in `legend`: a
   name of `assets/prefabs/islands`, `platforms` or `nature`, or a table with what is different here.
3. Name it in `assets/menus.toml` under `[[levels]]`. Give it a sky (`agentengine kits light`), a kind of ground (`grass`,
   `sand`, `snow`, `candy`) and a piece of music of its own, and put `clouds` and `far` below its middle.
4. Draw the `guide`, a third map: `a` is the start, `b` the next place to stand, past all stars to the goal. Over a hole
   it means the platform there. Name the island in `src/tests.rs`: `cargo test each_island -- --nocapture` follows the
   guide with stick and button alone, and says to which letter nobody comes.
5. `agentengine run --scene NAME "step 60; shot; shot --eye 23,60,30 --target 23,0,-45"` shows it, also from above.

One jump is 2.3 metres high and about 4 far, two are 4 high and 6 far. Leave a metre to spare. Show a new thing where a
fall costs nothing, then over a hole, then together with another. A flag stands before each part that can go wrong.

## What needs no code

- **How the hero runs and jumps**: `third_person.legs` in `prefabs/islands/hero.toml`. The gaps are made for these numbers.
- **Another hero**: `agentengine add character/knight`, then `extends = "knight"` there, without the line `look.colors`,
  which has the colours of the robot. Anybody of `agentengine kits character` who jumps will do.
- **Colours of the ground**: `kind` can be a picture of your own like `assets/textures/platforms/sand.webp`.
- **Hearts, the help after a loss, what a bee throws, coins for a heart, all seconds of the rush**: `assets/tune.toml`.
  What a person tunes: `dials.toml`.
- **A stretch from the side**: `aside.size` around a straight row, and `islands/camera-side` in the scene.
- **Something that moves**: `glides = { stops = [[7, 0, 0]], speed = 2.4 }` on any platform, spring or saw, with
  `round = true` in a circle. `spins`, `swings` and `falls` are in `src/kit/platforms.rs`.
- **A foe like those that are there**: a prefab with `extends = "islands/bee"` and its own `foe` and `look.colors`.
- **Texts and pages**: `assets/menus.toml`.

## What needs a little code

- **A foe with another idea**: its look is a prefab, its will a few lines in `src/foes.rs`. What stings is `hurts`.
- **Something new to take**: a `prize` with a `kind` of its own, `has("kind")` in `src/state.rs`, its effect in `src/show.rs`.
- **Something that the hero can do**, a dash or a ground pound: a field in `Wish` of `src/kit/third_person.rs`.

## All is well when

    agentengine check && agentengine test               # a minute: all islands to the last star, the rules, the pages
    agentengine run --scene peak "step 60; shot"        # then look at it
    agentengine playtest --scene dunes                  # bots: crashes, dead ends, where people fall
    agentengine critic                                  # what players would criticise
    agentengine motion --check "scene meadow; step 30; press jump; step 60"

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, no chance but a `Random` that is part of the state.
- What a player does is a `Command` from `controls` or `ui`. Agents send the same: `send {menu: {play: dunes}}`.
- `f32::sin` differs between computers. `agentengine_game::math::real::sin` does not.
- Pieces from `agentengine add` are in `src/kit`. Look there and in `agentengine kits` before you write a system
  yourself.
- `tests/rules.play` and `tests/pages.play` are scripts. The names of buttons come from `agentengine ui`.
- For players: `cargo run -- --export dist`.
