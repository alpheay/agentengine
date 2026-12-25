# {{title}}

A first person shooter on Agent Engine: four sectors of a silent station on a moon, each a map of text with a story of
cues, five weapons, five kinds of machines, three grades, and an endless mode. `agentengine help` is one page about the
program that builds, runs, inspects and tests it.

## Where is what

| | |
| --- | --- |
| `assets/scenes/{dock,labs,garden,roof}.toml` | the sectors: `map` and `above` are letters, `cue` is what happens |
| `assets/scenes/{holdout,title}.toml` | the endless mode, and what stands behind the title |
| `assets/prefabs/station.toml` | what each letter of a map means, the same in all sectors |
| `assets/prefabs/{hero,eyes}.toml` | how the player walks, what he has, his camera with the arms and the torch |
| `assets/prefabs/weapons`, `shots` | the numbers of the weapons; `arms/..` and `guns/..` are what they look like |
| `assets/prefabs/machines` | the machines: health, harm, how they fight, what they leave behind |
| `assets/bosses/foreman.toml` | the phases and attacks of the large one |
| `assets/waves/holdout.toml` | who comes when in the endless mode |
| `assets/grades/*.toml` | Visitor, Engineer, Veteran: how much harm, how fast the suit mends itself, how clever they are |
| `assets/{menus,hud}.toml`, `assets/ui` | the list of levels, all texts of the pages, colours and icons |
| `src/state.rs` | the state, the commands, the order of one tick, points, stars, what is seen over the picture |
| `src/cues.rs` | the story: `Cue` with all that a scene can say. `agentengine describe Cue` |
| `src/arms.rs`, `src/foes.rs` | weapons, `arms` (what the player has), stations, the well; hiding, dodging, bursting, grades |
| `src/bot.rs` | somebody who plays: for `agentengine playtest`, for the tests, and for `set pilot true` |
| `src/kit/*.rs`, `kits.toml` | pieces copied by `agentengine add`: `agentengine kits NAME` tells about one |

## How to change it

- **A new sector.** Copy `labs.toml`, draw another map, write its cues, and add it to `[[levels]]` in
  `assets/menus.toml`. Digits are doors, `@` is where the player begins, capitals are places. With `plan.ceiling = false` in
  its level you see it from above: `agentengine do "reload; scene NAME; set world/outside null; step 2; shot --view top"`.
  Then let the pilot walk through it (below). A cue is over when all its `foes` are down, and others wait for it with `after`.
  `seals` shuts doors for as long as a fight lasts, `shuts` until a cue `opens` them. `teaches` shows a key until it was used,
  and `wins` ends the sector.
- **A new machine.** Copy a file of `prefabs/machines`, change `health`, `enemy`, `foe`, `build` (its proportions) and `look`
  (its colours). Then it can be named in `foes` of a cue and of a wave. `agentengine kits foe` has other figures.
- **A new weapon.** Copy a file of `prefabs/weapons`, change `gun`, give it a free `weapon.place` (its key; a sixth one also
  stands in `PLACES` of `state.rs`), and copy the file of the same name in `prefabs/pickups`. `arms` has other weapons to
  extend. A gun with `flies` throws a prefab with a `shot`: see `shots/well.toml`.
- **Easier or harder.** First `harm` and `heals` of a grade, then `count`, `every` and `most` of a cue. The pilot is quicker than
  a person: ask the beginner, the average and the good player of `agentengine playtest --scene labs --time 5m --limit 5m`.
- **Another hero, look or story.** The arms are `parts.hands` in `eyes.toml`, and the figure of the title stands in
  `title.toml`. The colours of a sector are `plan.look.colors`, its light is `sky` and the lamps in `prefabs/lamps`. All that is
  said stands in `says` of the cues.
- **Without machines and guns** the maps, doors, levers, cues and pages stay: a game about looking around and finding out.

## One round

    agentengine do "reload; scene labs; step 60; shot"                  # after a change of a file
    agentengine restart "scene labs; set pilot true; step 1200; shot"   # after a change of the code
    agentengine do "scene labs; set pilot true; until menus/outcome != null --max 12000"

## Before you call it done

    agentengine test                                       # each sector is won by the pilot, saves, recordings
    agentengine playtest --scene labs --limit 5m           # bots: crashes, dead ends, how hard it is
    agentengine critic "scene labs; step 300"              # what players would criticise
    agentengine motion "scene labs; axis ahead 1; step 120" --check
    agentengine tune                                       # dials.toml: a person tries the numbers out

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, no chance but `State::random`, nothing kept outside. Then a
  recording gives the same game again. Use `agentengine_game::math::real::sin`, not `f32::sin`.
- What a player does becomes a `Command` in `controls` or `ui`. Agents, bots and recordings send the same.
- Before you write something new: `agentengine kits WORDS`, `agentengine recipes WORDS`, `agentengine describe NAME`.
- For players: `cargo run -- --export dist` builds the program with all files, and without the socket for agents.
