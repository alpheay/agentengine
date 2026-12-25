# {{title}}

A game in third person with sword and shield, on Agent Engine. One of three heroes goes down four floors to end the
Bone King. `agentengine help` is one page about the program that builds, runs, inspects and tests it.

## Where is what

| | |
| --- | --- |
| `assets/menus.toml` | Title, texts of all pages, tips, and the floors in their order |
| `assets/scenes/*.toml` | One file for each floor, with its map as text, and `title` |
| `assets/prefabs/keep/set.toml` | What the letters of the maps mean |
| `assets/prefabs/keep/*.toml` | Chests, fires, tables, graves, banners, the camera, the Warden |
| `assets/prefabs/foes/*.toml` | Each foe: health, blows, how it fights |
| `assets/bosses/*.toml` | What the Warden and the king do: phases, marks on the ground, words |
| `assets/heroes/*.toml`, `assets/prefabs/heroes/*.toml` | Who can be chosen: weapons and texts, and how he moves |
| `assets/loot/*.toml` | What can be found, and what it brings |
| `assets/rules.toml` | Easy, normal, hard, flasks, and what a fire sells |
| `src/state.rs` | The state, its commands, one step, keys, music, what a chest, a fire and an exit do |
| `src/hero.rs` | The hero: his weapon, looking at a foe, drinking, the ring of the mage |
| `src/things.rs` | Components for scenes: `holds`, `tells`, `sleeps`, `waits`, `bars`, `begins`, `fire`, `exit` |
| `src/pages.rs` | The choice on the title, and the page of a fire |
| `src/bot.rs` | How somebody would play it, for `agentengine playtest` and the tests |
| `src/tests.rs`, `tests/*` | Each floor can be won, a saved game goes on in the same way, the pages by gamepad |
| `src/kit/*.rs` | Pieces of the engine. `agentengine kits NAME` tells about each. Change them only if you have to |

## How do I

- **Add a floor.** Copy `assets/scenes/halls.toml`, draw its map, and write it into `[[levels]]` of `assets/menus.toml`.
  It needs one `begins` and an exit, `X`, or loot with `ends = true`. No code. Rooms are two storeys high, so that the
  camera has air: `plan.high = 2`. Only `throne` draws its storeys above by hand. Stairs go down where `;` leaves the
  floor open, to a second small map: copy `low`, `below` and `stairs` of `halls`. `agentengine check` names each letter
  of a map that nobody knows, and lists all.
- **Put somebody there.** `at = { letter = "s", rows = "$map", step = 3 }` is each `s` of the map, and
  `at = [12, 0, -30]` one place. `sleeps = {}` lets him sit until he notices somebody,
  `waits = { prefab = "foes/skeleton" }` rises from the ground.
- **Add a foe.** A new file in `assets/prefabs/foes` with `extends = "foes/skeleton"` and what is different. More of
  them: `agentengine kits foe`, such as `agentengine add foe/bandits`.
- **Add a weapon.** Its prefab with `extends = "blades/longsword"`, and a line in `weapons` of a hero. Each `weapon` in
  a chest brings the next one of that list.
- **Add a hero.** A file in `assets/heroes`, his prefab in `assets/prefabs/heroes`, and a figure with his name in
  `assets/scenes/title.toml`.
- **Change the colours of somebody.** `look.colors = { "#d93e43" = "#2060c0" }` in his prefab, for a hero in
  `assets/prefabs/heroes`. `agentengine describe models/knight.glb` lists the colours that a model has.
- **Say something.** `tells = { who = "A torn page", text = ".." }` once, `tells = { action = "block", text = ".." }`
  with the key as long as somebody is near and has not tried it.
- **Open a gate.** `opens.group = "x"` on the bars and on the handle of a lever, and the camera shows how it
  opens, or `bars.foe = "warden"`: shut while he fights. A locked door has `opens.key = "gold"`, and loot with
  `key = "gold"` fits.
- **Make another game of it.** The words are in `assets/menus.toml`, `tells` and `assets/loot`. The look is the `sky` of
  each scene, `plan.look.tint`, the torches, and the set: `agentengine kits level/plan` tells how another one is made.
- **Make it easier or harder.** `assets/rules.toml` first. `agentengine tune` shows the ten values of `dials.toml`.

## All is well when

    agentengine check                                    # each file, with line and fix
    agentengine test                                     # rules, a bot that wins each floor, the pages
    agentengine playtest --scene halls --time 60s        # no crash, no dead end, how hard it is
    agentengine motion "hold shift; axis ahead 1; step 90; press dodge; step 60" --check
    agentengine critic                                   # what a player would criticise

For whoever changes a floor: `HERO=mage SCENE=crypt LEVEL=Hard SHOTS=.x/shots cargo test --release -- --ignored
--nocapture watch` lets the bot play it, with a picture every six seconds. With `rates` in place of `watch` a
beginner, an average and a good player show how often they win and where they fall (`SCENE=throne LEVEL=Hard
SKILL=average` for some of them).

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, no chance but `Random` from the state, no `HashMap`.
- What a player does becomes a `Command` in `controls` or `ui`. Agents send the same with `send`.
- Scenes and prefabs need no build: `agentengine do "reload; scene halls; step 60; shot"`. After a change of code:
  `agentengine restart "step 60; shot"`.
- Look before you make something yourself: `agentengine kits`, `agentengine recipes`, `agentengine describe`.
- For players: `cargo run -- --export dist`. `CREDITS.md` and `NOTICES.txt` belong to it.
