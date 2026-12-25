# The map of this game

A small astronaut looks for the parts of a ship, in eight levels that are drawn with letters. Between them is a camp with
the ship, a door for each level, suits for those who find stars, and a lever for how hard it is.
`agentengine help` is one page about the program that builds, runs, inspects and tests it.

| | |
| --- | --- |
| `assets/scenes/one.toml` .. `eight.toml` | The levels. `camp.toml` is the place between them, `title.toml` is behind the title |
| `assets/prefabs/land/*.toml` | The looks: meadow, hills, lake, cave, lava, snow, dusk, night. `any.toml` says what each letter is |
| `assets/prefabs/thing`, `foes-flat`, `camp` | What stands at the letters |
| `src/state.rs` | The game: commands, one step, what is won and lost, what is kept, the signs over the picture |
| `src/level.rs` | Makes ground, water, lifts, wind and all things out of the letters, and tells mistakes |
| `src/things.rs` | Coins, stars, keys, locks, bricks, wind, planks that give way, the avalanche, signs |
| `src/boss.rs` | The Slime King. `src/camp.rs`: the doors, the ship, the suits, the lever |
| `src/pilot.rs` | Somebody who can play: the bots use it, and the test that takes every star. The game does not need it |

How the hero runs and jumps is in `src/kit/platformer.rs`, foes are in `src/kit/enemy_flat.rs`, pages in `src/kit/menus.rs`.

## What needs no code

A running game takes all of this over at once, and `agentengine check` tells what is wrong in it, with line and column.

- **A level**: copy `assets/scenes/two.toml` and draw. `agentengine describe Stage` explains the letters of ground, water,
  lifts and wind, `land/any.toml` has the rest. The pictures of `plan` stand side by side. It has three stars, or
  none as long as you only try it out. Then add a `[[levels]]` with its name to `assets/menus.toml`, and one more `D` to
  `camp.toml`: that is its door, counted from left to right.
  `agentengine run --scene two "step 5; shot"` shows the beginning, `shot --view '{"center": [60, 8], "height": 16}' --size 1900x500` a long piece of it.
- **How far can he jump?** Three cells up and four to the side with ease, five at most. A spring throws him six cells up,
  a dash carries him three cells more. A gap that looks possible has to be possible.
  Out of water he comes up one cell. Lava throws him high, for a heart.
- **What makes a level special** is written over its `stage`: `parts.hero.platformer.walls = true` or `.dash = true` for what he
  can do from the beginning, `parts.wind-2.gust.rests = 1.5`, `parts.avalanche-1.avalanche.speed = 5`,
  `parts.saw-1.lift = { by = [6, 0], seconds = 2 }`. Things are counted from left to right.
- **A foe**: a file in `assets/prefabs/foes-flat`, and a letter for it in `stage.stands` of `land/any.toml`. `enemy_flat.does` has
  ten ways to behave: `agentengine describe EnemyFlat`. `agentengine kits foe/flat` has more pictures.
- **A look**: copy a file of `land`. It has the ground, the hills behind, the plants, the light, the music and the air.
  `stage.haze` colours each layer behind, and `parts.camera.camera2.background` the sky: a new time of day in six lines.
- **The hero**: `assets/prefabs/player.toml`. All numbers of moving: `agentengine describe Platformer`. Another colour
  from the beginning is `sprite.image = "sprites/hero/pink.webp"` there: this folder has his suits. Who has played already
  keeps the suit he wears. Which one waits in the camp for how many stars is in `assets/prefabs/camp`.
- **How hard it is**: `assets/modes.toml`, with what the bots make of it, and how many coins are one more try. **What a person
  tunes**: `dials.toml`, with `agentengine tune`.
- **The story**: names of the levels, title and all words in `assets/menus.toml`, signs in the levels. The parts of the ship
  are pictures of `assets/sprites/home/ship.webp`, each level names its own, and `PARTS` in `src/camp.rs` has their order.

## What needs a little code

- **Something new to take**: a line in `Gift` of `src/things.rs`, what it does in `give` of `src/state.rs`, a prefab, a letter.
- **Something new that moves**: a component and its `step` in `src/things.rs`, as `Crumbles` or `Avalanche` do it.
- **Another boss**: `Does` in `src/boss.rs` is what he can do, one after the other. A second one is a second component.

## All is well when

    agentengine check && cargo test                                    # plays all levels with all stars, in seconds
    agentengine run "step 90; shot" && agentengine run --scene five "step 60; shot"
    agentengine run --scene one "step 5" && agentengine motion "hold right; step 60; press jump --for 14; step 60" --check
    agentengine playtest --scene two --time 60s                        # bots: dead ends, how hard it is
    agentengine critic                                                 # what players would criticise

The first test plays every level of `menus.toml` with all of its stars, so a new one is proved without a word. Where it
cannot go on it tells the level, where the hero stands and which stars are left. The pilot knows runs, jumps, dashes, walls,
ladders, lifts, springs, water and wind. What you invent beside those it has to learn, in `Spot` and `hops` of `src/pilot.rs`.

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, no chance but a `Random` in the state.
- What a player does is a `Command`, sent in `controls` or `ui`. Agents send the same: `send {move: {walk: [1, 0], jump: true}}`.
- `f32::sin` differs between computers. `agentengine_game::math::real::sin` does not.
- Pieces from `agentengine add` are in `src/kit`. Look there and in `agentengine kits` before you write a system yourself.
- For players: `cargo run -- --export dist`. The icon is `assets/icon.png`.
