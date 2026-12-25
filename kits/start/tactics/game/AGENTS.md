# The map of this game

Turns on a board in space. The dead tell what they will strike, then the player moves the heroes, then it happens.
Nothing is left to chance. `agentengine help` is one page about the program that builds, runs, inspects and tests it.

| | |
| --- | --- |
| `src/rules.rs` | The rules, without any picture: `Battle` with `walk`, `strike`, `end_round`. What happens is written into `told` |
| `src/mind.rs` | What the dead do, and what a good player would do. Both try everything on copies of the battle. One of the dead thinks in each tick (`thinks` in `Show`), so that no tick takes long |
| `src/show.rs` | The board as a world, and what was `told`, shown one thing after the other. `seen` is the battle as far as it was shown |
| `src/why.rs` | Why a click on this cell does nothing: one short text for each reason |
| `src/state.rs` | The game: title, battle, result. Commands, keys, undo, and what a click would do (`Sight`) |
| `src/pages.rs` | Signs over heads and all pages, and which part of the picture they take (`room`). `src/files.rs`: what the files can say |
| `src/tests.rs` | The rules, how hard each battle is, a battle from the title to its end, saved games, undo. The road has its own |

<!-- ROAD { -->
`src/road.rs` lies over all of this: the way from battle to battle, with stops, gifts and joining heroes. `src/dice.rs`
makes boards by a formula for it. The other files know them only in the lines that are marked with `ROAD`.
<!-- ROAD } -->

## What needs no code

All of these are read again while the game runs, and `agentengine check` tells what is wrong in them.

- **A battle**: copy `assets/battles/ford.toml`. Its comments have all letters, `agentengine describe Field` all keys.
  `agentengine run --scene NAME "step 200; shot"` shows it. A `[[levels]]` in `assets/menus.toml` with its `name` lets the
  player choose it.
<!-- ROAD { -->
- **A stop on the road**: name a battle in a `[[stops]]` of `assets/road.toml`, and write its letter into the `map` there.
<!-- ROAD } -->
- **How hard is it?** `GAMES=50 cargo test balance -- --nocapture` tells how often a beginner, a middling and a good player
  win each battle on each level. On `Fair` 70 / 90 / 100 % is right for the middle of the road.
- **Somebody new**: a file in `assets/kinds`: health, steps, and a `strike` made of `aim`, `far`, `area`, `harm`, `push`,
  `behind`, `fire`. Its `letter` stands in the `things` of a battle. Without one and with `side = "us"` it is a hero, who
  comes by the `team` of a battle. `prefab` is the figure: `agentengine add character/wolf`, then `prefab = ["wolf"]`.
  `[show]` has its icon (a name of `src/kit/icons.rs`), its `clip` (a movement of its graph in `assets/animations`: a wolf
  has `strike` or `howl`), its `voice` (none for an animal), sounds and what flies.
- **A hero who looks different**: `prefab` in its kind, such as `knight-black`, or other colours: in its `[show]`
  `look.look.colors = { "#d93e43" = "#e0a030" }`. `agentengine kits character/knight` tells about both.
<!-- ROAD { -->
- **A gift**: a file in `assets/gifts`. `add` names the numbers of the kind that grow.
<!-- ROAD } -->
- **Difficulty**: `assets/levels.toml`. **Camera, pace, flowers**: `assets/board.toml`. **What a person tunes**: `dials.toml`.
- **The look**: a cell is a prefab in `assets/prefabs/ground`, a thing in `thing`, a mark in `mark`, what is far below in
  `far`. In `mark` blue is where one can walk, yellow whom one can strike, ticks how far a strike reaches, and blue stripes
  from where it would. The pictures have a dark edge, to be seen on every ground. `light = "sunset"` in a battle takes `light-sunset`: `agentengine kits light` has more.
- **The story**: `name`, `text` and `says` of the battles, names in the kinds. **Title and texts of the menus**:
  `assets/menus.toml`. What stands behind the title is `[title]` in `assets/board.toml`. The icon is `assets/icon.png`.

## What needs a little code

- **A new ground**: a line in `Ground` of `src/rules.rs`, its letter in `of`, what it does in `push` or `burn`, and a prefab.
- **A new form of a strike**: `Area` and `hits` in `src/rules.rs`. The preview, the minds and the bots follow by themselves.
- **A new rule**: change `src/rules.rs` and write a case into `the_rules_hold`. If something new is to be seen, add an
  `Event` and show it in `act` of `src/show.rs`. `play_on` in the tests compares what is seen with what is, after every
  move. `Goal` has six ways to win.
- **A new page**: write its place into `room` of `src/pages.rs`, or for a wide one below into `bottom` of
  `assets/board.toml`. The camera then goes back until nobody on the board stands behind it, at every size and turn.

## Another game on this board

<!-- ROAD { -->
For a duel, a skirmish with cards or a single battle nobody has to understand the road. `sh without-road.sh` takes it out:
it deletes `src/road.rs`, `src/dice.rs`, `assets/road.toml` and `assets/gifts`, and every line that is marked with `ROAD`.
What stays is a whole game of single battles, without a warning, and all that this page says below and above still holds.
<!-- ROAD } -->

1. **What is played**: each `[[levels]]` in `assets/menus.toml` is the battle with that `name`. The `team` in its file says
   who stands at `1`, `2` .. Delete the battles that you do not want, and name yours in `FIRST` and `LONG` of `src/tests.rs`.
2. **What is counted**: `Tally` in `src/state.rs`, and `finish` with the texts for won and lost.
3. **Two sides that take turns**, for two players or against the computer: about 35 lines in `src/state.rs`. Whose pieces
   are moved is only asked in `State::mine`, by the choice, the previews, the reasons, the cards and the keys. So give the
   state a `turn: Side` and return it there. In `Command::End` of `fight` the first end sets it to `Side::Them`, and the
   second one back to `Side::Us` and calls `end_round`. In `think_on` leave out the part with `mind::think`: nobody
   announces a strike any more. For the computer call `mind::advise` in `step` while `turn` is `Side::Them` and all has
   been shown. It answers for `Side::Us`, so ask it about a copy of the battle with the sides exchanged, do what it says,
   and end the turn at `None`. The pieces of the other side are kinds with `side = "them"` and a `letter`.
   Then `think`, `way_to_strike`, `think_all` and `play_out` of `src/mind.rs` have no work any more and can go, with
   their tests.
4. **A hand of cards**: `agentengine add flat/cards`, then `cards::hand(ui, ..)` at the end of `battle_page` and
   `bottom = 0.3` in `assets/board.toml`: the camera makes room, and the company stands in a pile to the left of the cards.
   A card that somebody plays is a `Strike` in a file: write it into `strike` of the chosen piece before `look`, and
   reach, preview, reasons and the minds follow by themselves.

## All is well when

    agentengine check && cargo test                                     # 10 seconds, plays the whole road
    agentengine run "step 90; shot" && agentengine run --scene king "step 200; shot"
    agentengine playtest --time 60s                                     # bots: crashes, dead ends, how hard it is
    agentengine critic                                                  # what players would criticise

Look at the pictures yourself. `agentengine motion "send click; step 200" --check` finds trembling and sliding feet.

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, no chance but a `Random` in the state. The rules have no
  chance at all, except in how clever the dead are.
- Pages take less room with `ui.size()`, and the camera goes back for them: `Command::Room`. Look at a new page with
  `player preferences/interface 1.3; ui; step 60; shot` and with `shot --size 960x540` too.
- What a player does is a `Command`, sent in `controls` or `ui`. Agents send the same: `send {point: [3, 2]}; send click`.
- `f32::sin` differs between computers. `agentengine_game::math::real::sin` does not.
- Pieces from `agentengine add` are in `src/kit`. Look there and in `agentengine kits` before you write a system yourself.
- For players: `cargo run -- --export dist`.
