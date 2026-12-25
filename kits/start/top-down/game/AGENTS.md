# {{title}}

A game on Agent Engine, seen from above: a ranger guards a camp for seven nights. By day there is wood, herbs, animals
and chests to find, at night they come for him and for his fire. After each night he takes one of three gifts. The long
night has no end, only a best result. `agentengine help` is one page about the program that builds, runs and tests it.

## Where is what

| | |
| --- | --- |
| `assets/nights.toml` | the seven days and nights: names, words, light, weather, season, animals, the find of the day |
| `assets/waves/*.toml` | who comes in which night, when, and from where |
| `assets/gifts.toml`, `assets/levels.toml` | what one can choose from, and how hard it is |
| `assets/game.toml` | the numbers: length of a day, bow, embers, storm, fire, fence |
| `assets/scenes/valley.toml` | the valley: land, brook, paths, woods, camp, and the places with names |
| `assets/scenes/title.toml` | the same valley behind the title page: who sits at the fire, the hour, the camera |
| `assets/prefabs/valley/*.toml` | foes, animals, trees, the lights of the nights (`night-red`) and things of this game; `foes/..`, `arms/..` are of the pieces |
| `assets/bosses/winter.toml` | the phases and attacks of the last night |
| `assets/{menus,hud}.toml`, `assets/ui` | the title page, all texts of the pages, icons, colours |
| `src/state.rs` | the state, the commands, the keys, and the order of one tick |
| `src/nights.rs` | day, dusk, night, dawn; what is won and lost; weather |
| `src/ranger.rs`, `src/camp.rs` | bow, embers, storm, gifts; fire, fence, thieves and breakers |
| `src/wild.rs`, `src/pages.rs` | animals, wood, chests, the dog; signs at the edges and cards |
| `src/bots.rs` | somebody who plays: for `agentengine playtest`, for the tests, and for `set run/pilot 15` |
| `src/kit/*.rs`, `kits.toml` | pieces copied by `agentengine add`: `agentengine kits NAME` tells about one |

## How to change it

- **A new night.** Copy a block of `nights.toml` and a file of `waves`. The number of nights is the number of blocks. In a
  wave, `places` are entities of the scene: `east` is one of `east-1`, `east-2`. `light` names the prefab with its colours,
  and `turns` brings another season with the wave that is `special`. Look at it alone, as below.
- **A new foe.** Copy a file of `prefabs/valley`, such as `thief.toml`: `extends` names a foe of the pieces (`agentengine kits
  foe`), the rest is what is different: `health`, `enemy` (how it fights), `fighter`, `build`, `look`. Then name it in a wave. With
  `changes.raids.what = "fire"` or `"fence"` in the wave, it goes for that first.
- **A new gift.** A block in `gifts.toml`. What it `adds` is a field of `Power` in `ranger.rs`; for something quite new, add a
  name to the list `power!` and use `self.run.power.name` where it counts.
- **Another weapon.** `parts.bow` of the player in `valley.toml` is a `gun`: `flies` names what it shoots. Its harm and speed
  come from `game.toml`, see `shoot` in `ranger.rs`.
- **Another hero.** `prefab` of `[entities.player]` in `valley.toml`. `agentengine kits character` has others, and `agentengine describe
  models/..` tells their colours, which `look.colors` changes. What he holds in his hands and is not the bow goes with
  `remove = ["parts.dagger"]`. The ranger's `graph` is `archer`: one without it does not draw the bow.
- **Another land.** `valley.toml`: `terrain`, `scatter`, the path and the brook are lists of points. Keep the names of the places,
  or change them in `nights.toml` and `waves`. `agentengine shot --view top` shows all of it.
- **Another story.** All that is said is in `nights.toml`, and in `Outcome` in `nights.rs`: space colonists at a reactor, a
  lighthouse in a storm. Without nights: leave out `go_on` in `state.rs`, and the valley is a place to walk and hunt in.

## One round

    agentengine do "reload; step 60; shot"                              # after a change of a file
    agentengine restart "step 60; shot"                                 # after a change of the code
    # The fourth night alone, with somebody who plays it:
    agentengine run --scene valley "step 20; press 2; step 1; set run/night 4; set run/ticks 4200; set run/pilot 15; step 1500; shot"

## Before you call it done

    agentengine test                                    # each night can be survived, saves, recordings
    agentengine playtest --limit 5m                     # bots: crashes, dead ends, how hard it is
    agentengine critic tests/tour.play                  # what players would criticise, on all pages
    agentengine run "scene valley; step 20; press 1" && agentengine motion "hold w; step 120; press space; step 60" --check
    agentengine tune                                    # dials.toml: a person tries the numbers out

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, no chance but `run.random`, nothing kept outside. Then a
  recording gives the same game again. Use `agentengine_game::math::real::sin`, not `f32::sin`.
- What a player does becomes a `Command` in `controls` or `ui`. Agents, bots and recordings send the same.
- Before you write something new: `agentengine kits WORDS`, `agentengine recipes WORDS`, `agentengine describe NAME`.
- For players: `cargo run -- --export dist` builds the program with all files, and without the socket for agents.
