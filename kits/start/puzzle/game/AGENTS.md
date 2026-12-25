# The map of this game

A small robot pushes things to their places, from cell to cell, one room after the other. `agentengine help` is one page
about the program that builds, runs, inspects and tests it.

| | |
| --- | --- |
| `src/rules.rs` | The rules, without a picture: `Plan` never changes, `Now` is where everything is, `Now::go` is a step |
| `src/solve.rs` | Finds the shortest way by trying all: for the hints, the bots and the proof of each level |
| `src/level.rs` | What the files of levels, rooms and things can say, and what is wrong in them |
| `src/house.rs` | A level becomes a world: floor, walls, furniture, garden, camera |
| `src/state.rs` | The game: commands, keys, undo, hints, stars, and one step of it |
| `src/show.rs` | What one sees and hears of a step when the rules are done with it |
| `src/pages.rs` | Signs over the game, and the page with all levels. Every other page is `system/menus` |
| `src/proof.rs` | Tests, and the tool that looks for levels |

## A new level

1. Draw it as `assets/levels/kitchen-6.toml`. `agentengine describe levels` has all letters and lines.
2. `cargo test levels -- --nocapture` solves every level. It tells the `best` that belongs into the file, and how hard
   each one is: `turns` is how often another thing or another direction comes next, `lost` how much of what can happen
   has no way out any more. Below 4 turns is an idea to learn, from 10 on it is for the end of a room.
3. Too easy? `LEVEL=kitchen-6 cargo test --release dig -- --ignored --nocapture` moves the same things around for a
   minute or two and prints harder ones. Too hard? With `MOST=24` before it they stay below 24 steps.
4. `agentengine run --scene kitchen-6 "step 60; shot"` shows it. Nothing that matters may stand behind something tall.

A good one has one idea, a small room, and a first try that fails for a reason that one understands. Levels stand in the
order of their numbers, shorter ones first. `tells` is for the first level with something new.

## What needs no code

The running game reads all of these again, and `agentengine check` tells what is wrong in them.

- **A room**: copy `assets/rooms/living.toml`. It names floor, walls, light, garden, and the furniture `0` to `9`.
  `agentengine kits level/home` has more furniture, `agentengine kits material` and `light` more floors and light.
- **Something to push**: a file in `assets/things` with a letter and a prefab. `c k l n o p q r t` are taken.
- **How strict it is, how fast it goes, how high it hops**: `assets/tune.toml`. What a person tunes: `dials.toml`.
- **The hero**: `figure` in `assets/prefabs/puzzle/robot.toml` can be anybody of `agentengine kits character` who has the
  movements `dance`, `sleep` and `jump`: all people do. `agentengine add character/ranger` first. `src/show.rs` plays
  them, and lets the bone `head` look up. The twin is `mirror.toml`, the dog `dog.toml`.
- **Texts and the title page**: `assets/menus.toml`. The room behind it, its camera `eye`, and what the robot does there
  is `assets/levels/title.toml`.

## What needs a little code

- **A new rule**: a letter in `Plan::read`, what it does in `Now::go` or `Now::slide`, a case in the test `rules`, its
  look in `Make::floor`, and its square in `small` of `src/pages.rs`. Solver, hints, undo and bots follow by themselves.
  What a step can change has to be in `Now` and in `Now::key`.
- **Another game**: goblins push barrels, a ship lies in the harbour, letters make words. Change `is_won` and the files.
- **More than 8 things or 4 rugs, or a map of more than 255 cells**: `THINGS`, `RUGS` and `At` in `src/rules.rs`.

## All is well when

    agentengine check && agentengine test               # a few seconds: solves and plays all levels to the last page
    agentengine run --scene hall-3 "step 60; shot"      # then look at it
    agentengine playtest --scene hall-3                 # bots: crashes, dead ends, how long a level takes
    agentengine critic                                  # what players would criticise
    agentengine motion --check "scene living-1; step 30; send {go: up}; step 40"

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, no chance but a `Random` that is part of the state.
- What a player does is a `Command` from `controls` or `ui`. Agents send the same: `send {go: up}`, `send undo`.
- `f32::sin` differs between computers. `agentengine_game::math::real::sin` does not.
- Progress is kept by the title of a level, so a new title begins without stars.
- Pieces from `agentengine add` are in `src/kit`. Look there and in `agentengine kits` before you write a system
  yourself.
- `tests/pages.play` plays the pages with their buttons. The names of these come from `agentengine ui`.
- For players: `cargo run -- --export dist`.
