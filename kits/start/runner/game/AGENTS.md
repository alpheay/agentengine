# The map of this game

A fox runs home by itself, and the player has one key: jump. Three runs lead to a house, the fourth goes on for as long as
one can. The way is put together out of small pieces while somebody runs over them, and a day passes behind it.
`agentengine help` is one page about the program that builds, runs, inspects and tests it.

| | |
| --- | --- |
| `assets/pieces/*.txt` | The pieces of the way, as pictures out of letters |
| `assets/scenes/meadow, hill, stones, endless` | The runs: how long, how fast, which pieces, which lands, when it begins. `common.toml` is in all of them |
| `assets/lands/*.toml` | What a stretch is made of: ground, plants, walls, light, the sound of feet |
| `assets/day.toml` | The hours: colours of the sky, the light, when lamps are lit |
| `assets/modes.toml` | How hard it is: three paces |
| `assets/prefabs/run/*.toml` | What stands at the letters: gems, cherries, animals, mushrooms |
| `src/state.rs` | The game: one step, hearts and gems, what is won and lost, the camera, the signs over the picture |
| `src/way.rs` | Reads the pieces and tells mistakes, chooses the next one by chance, lays it, and forgets what is behind |
| `src/things.rs` | Animals, gems and mushrooms, and what happens when the fox meets them |
| `src/sky.rs` | Shows the hour of the day |
| `src/pilot.rs` | Somebody who can play: the fox behind the title, the bots, and the tests that prove the pieces |

How the fox jumps is in `src/kit/platformer.rs` with its numbers in `assets/prefabs/player.toml`, pages are in `src/kit/menus.rs`.

## What needs no code

A running game takes all of this over at once, and `agentengine check` tells what is wrong in it, with line and column.

- **A piece of the way**: a file in `assets/pieces`. `agentengine describe Piece` has the letters. It begins and ends with even
  ground, `from 200` keeps it for later, `slow` and `fast` say for which speeds it is. `cargo test` runs over each at four
  speeds, so one that cannot be passed is told with its name. To look at it, make it the `first` of a run:
  `agentengine run --scene endless 'set course/course/first ["my-piece"]; restart; set auto true; step 90; shot'`,
  or write it there in the scene for as long as you try.
- **How far does the fox jump?** 3.4 cells high while the key is held, 1.2 at least, and once more in the air for 2.5. How wide
  depends on the speed: a jump lasts 0.7 s and both together 1.4 s, so at 7 metres a second 5 cells and 9 cells.
- **A run**: copy a scene, add it to `[[levels]]` in `assets/menus.toml`. The same `dice` is always the same way, 0 is another one
  each time. `medals` is how many gems are a star, or how many metres where the way has no end.
- **A land**: a file in `assets/lands` and its name in `lands` of a run. Tiles are in `sprites/pixel/tiles.toml`, trees and
  rocks in `things.toml` beside it. Each land but the first of a run begins with a cherry, `assets/pieces/cherry.txt`.
- **An animal**: a prefab in `assets/prefabs/run` with a `foe` that walks, hops or flies. For a letter of its own add a line to
  `THINGS` in `src/way.rs`.
- **Another runner**: `extends` and `sprite` in `assets/prefabs/player.toml`. `agentengine kits flat` has more figures, with the
  same names of clips.
- **How hard it is**: `assets/modes.toml`. **What a person tunes**: `dials.toml`, with `agentengine tune`.
- **All words**: `assets/menus.toml`, and the hints in the pieces themselves.

## What needs a little code

- **Something new to take or to meet**: a component and `meet` in `src/things.rs`, a line in `Met`, what it does in `meet` of
  `src/state.rs`, a prefab, a letter in `THINGS`.
- **Another key**, to duck or to dash: `Command` and `controls` in `src/state.rs`, then `me.wish`. The pilot has to learn it too,
  in `flies` of `src/pilot.rs`, because it proves the pieces.

## All is well when

    agentengine check && cargo test                          # runs over every piece, and all the runs to their end
    RUNS=100 cargo test without_end                          # the same with a hundred ways that are put together by chance
    agentengine run "step 90; shot"                          # the title, with the fox that runs by itself
    agentengine run --scene hill "set auto true; step 900; shot"       # `auto`: it plays by itself
    agentengine run --scene endless "step 60" && agentengine motion "press jump --for 14; step 60" --check
    agentengine playtest --scene meadow --time 60s --games 10          # bots: how hard it is
    agentengine critic                                       # what players would criticise

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, no chance but a `Random` in the state.
- What a player does is a `Command`, sent in `controls` or `ui`. Agents send the same: `send jump`.
- `f32::sin` differs between computers. `agentengine_game::math::real::sin` does not.
- For players: `cargo run -- --export dist`. The icon is `assets/icon.png`.
