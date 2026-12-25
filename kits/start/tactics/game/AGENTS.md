# The map of this game

Turns on a board in space. The dead tell what they will strike, then the player moves the heroes, then it happens.
Nothing is left to chance.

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

Another game on this board, such as a duel, two sides that take turns or a hand of cards: `ANOTHER-GAME.md`.

## All is well when

    agentengine check && cargo test                                     # 10 seconds, plays the whole road
    agentengine run "step 90; shot" && agentengine run --scene king "step 200; shot"
    agentengine playtest --time 60s                                     # bots: crashes, dead ends, how hard it is
    agentengine critic                                                  # what players would criticise

Look at the pictures yourself. `agentengine motion "send click; step 200" --check` finds trembling and sliding feet,
and `agentengine do "send point [3, 1]; step 1; film { send click; step 90 }"` shows a move as one strip of pictures.

## Rules of this game

- The rules have no chance at all, except in how clever the dead are.
- Pages take less room with `ui.size()`, and the camera goes back for them: `Command::Room`. Look at a new page with
  `player preferences/interface 1.3; ui; step 60; shot` and with `shot --size 960x540` too.
- Agents send the commands of the player: `send {point: [3, 2]}; send click`.
