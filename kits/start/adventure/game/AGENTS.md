# The map of this game

A postman comes to a village at a lake, and one letter is for whoever roars below the old temple. Pixels, seen from
above. `agentengine help` is one page about the program that builds, runs, inspects and tests this game.

| | |
| --- | --- |
| `src/state.rs` | The game: what is remembered, the keys, all commands, and the order in which a tick goes |
| `src/maps.rs` | From map to map, doors, rooms, what stays as it was left, the light of the day, sleeping |
| `src/fight.rs` | Sword, bow, arrows, lava and spikes, what falls out of pots, difficulty |
| `src/works.rs` | Levers, crystals, plates, gates, chests, bridges, stones to push |
| `src/guardian.rs` | The great frog at the end |
| `src/folk.rs` | People who stroll, hens, clouds, smoke, birds: whatever only lives |
| `src/look.rs` | Hearts, signs and pages over the world |
| `src/bot.rs` | A player who knows the way, for `agentengine playtest` and the tests |
| `src/kit/*` | Pieces from `agentengine add`: bag, shop, talks, tasks, foes, menus. Look there before you write a system |

## What needs no code

The running game reads all of these again (`agentengine do "reload; step 30; shot"`), and `agentengine check` tells what is
wrong in them. Each file says on top what can be written there.

- **A map**: copy `assets/scenes/shop.toml` (a house) or `wood.toml` (outside). `plan` is the ground in letters, and
  things stand by name or at a letter of the plan. `[entities.place]` has its name and music. Then a `door` there
  and one back: `door = { to = "mill/out" }` names scene and entity. `agentengine run --scene mill "step 90; shot"` begins there,
  and `send {go: mill/out}` goes there in a running game.
- **A room of the temple**: more rows in the plan of `temple.toml`, an entity with `chamber`, and its gates and levers:
  `gate = { when = "lever-1/trigger/on" }` or `gate = { lock = "key" }`, `chest = { holds = { bow = 1 }, when = "foes == 0" }`.
- **Somebody who talks**: a prefab like `assets/prefabs/folk/tilly.toml`, a talk like `assets/dialogues/tilly.txt`.
  `agentengine describe dialogues` tells how lines, answers and conditions are written. Talks know `quest.NAME`,
  `bag.ITEM`, `hour`, `map`, `party`, `beaten`, and send commands: `[send rest]`, `[give coin 5]`.
- **A task**: a file in `assets/quests`. `below.toml` is the story, `hens.toml` a small one.
- **A thing, a price**: a file in `assets/items` (`worth` is the price) and a picture of that name in
  `assets/sprites/items.webp`. What a merchant sells is his `bag` in his scene.
- **A foe**: one of `assets/prefabs/foes` or `assets/prefabs/foes-flat` by its name, or a prefab like `foes/racoon.toml`.
  `agentengine describe enemy_flat` lists nine ways to behave. Its picture needs clips with the plain names `idle`, `walk`,
  `hurt`, `die`, as in `sprites/foes` and `sprites/dungeon`. Those in `sprites/town` have one for each side (`walk-down`),
  and as a foe nobody sees them: copy such a file and name the clips anew, as `sprites/foes/bat.toml` does.
- **How hard it is**: `assets/effort.toml`. **The light of the day**: `assets/day.toml`. **Title, words, credits**:
  `assets/menus.toml`.
- **Colours of all pages**: `assets/ui/letter.toml`. Boards, buttons and slots are a picture, and `surface` does not change
  it. For another look copy `royal.toml`, `iron.toml`, `frost.toml` or `playful.toml` over it, which lie beside it.

## What needs a little code

- **Another hero**: `image` in `assets/prefabs/pip.toml`, and his face in `portrait`. `sprites/town/ninja.webp` and
  `ninja-green.webp` have all clips but `shoot-down`, `-up` and `-side`: he only stands still when he shoots. What clips are
  asked for is in `pip.toml` (`walks`) and in `pose` of `fight.rs`. The title has him too, in `scenes/title.toml`.
- **Another weapon**: a place in `wears` of the bag, an `Act` in `fight.rs` with its ticks, a key in `state.rs`.
- **Another guardian**: `Does` in `guardian.rs` is a list of what he does, and each has its clip and what comes next.
- **Another thing that moves**: a component in `works.rs`, added in `State::types`. If it is on or off, give it a `trigger`.
  What shall stay as it was left has to be in `leave` and `settle` of `maps.rs`.
- **Another story**: talks and tasks alone. The game ends with `[send finish]` in `assets/dialogues/village.txt`.

## All is well when

    agentengine check && agentengine test        # plays the whole game once, 15 seconds
    agentengine playtest --time 240s --jobs 4    # three kinds of players, the whole game
    agentengine critic "act title/entries/play click; step 200"
    agentengine run --scene wood "step 60" && agentengine motion --check "hold up; step 90; hold right; step 60"

Save where you are, and go on there after each change: `agentengine do "save bridge"`, later `do "load bridge; step 60; shot"`.
A saved state keeps the entities of its map. Leave the map and come back to see a change in a scene.

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, no chance but `chance(tick, place)` or a `Random` that is
  part of the state. `f32::sin` differs between computers, `agentengine_game::math::real::sin` does not.
- What a player does is a `Command` from `controls` or `ui`. Agents send the same: `send strike`, `send {go: inn/out}`.
- Whoever waits in a talk, a page or a change of the picture waits for all: ask `State::waits`.
- Names of components must not be those of a piece: there is a `Trigger` here because `Switch` was taken.
- What a person tunes is in `dials.toml`: `agentengine tune` shows it, `tune --changes` tells what came of it.
- For players: `cargo run -- --export dist`. The pictures are CC0, see `CREDITS.md`.
