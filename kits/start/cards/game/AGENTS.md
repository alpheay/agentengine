# The map of this game

A duel with cards over a small island. Each turn: draw, pay with energy, put beings on cells or cast a spell. A being
that comes takes every weaker foe beside it. Whoever holds more cells after the last round wins. `agentengine help` is
one page about the program that builds, runs, inspects and tests it.

| | |
| --- | --- |
| `assets/cards.toml` | All cards. The text on a card is made of what it `does`, so it is always true |
| `assets/duels/*.toml` | The duels in their order: island, foe, deck, how it thinks, what it says, the cards one can win |
| `assets/tune.toml` | The deck of the player, the three levels of difficulty, how long things are shown |
| `assets/scenes/table.toml` | The table: wood, candle, lamps, and the places of all piles of cards |
| `src/rules.rs` | The rules without a picture: `Isle::play` is a card, `Duel` a game, `Mind::think` the foe |
| `src/duels.rs` | What the files of the duels can say, and what is wrong in them |
| `src/state.rs` | Commands, keys, one step, difficulty, the card after a victory, the long evening, and the bots |
| `src/show.rs` | What one sees and hears of `Told`, the preview, the numbers beside the island, the colours of the sides |
| `src/proof.rs` | Tests, and the table with the odds |

## A new card

A few lines in `assets/cards.toml`, and its name in a deck or among the `gifts` of a duel. The running game takes it at
once. `agentengine describe Does` has everything a card can do, while the game runs.

    [owl]
    name = "Owl"
    cost = 3
    strength = 3
    does = ["flies", { draws = 1 }]
    image = "sprites/platformer/bee.webp"      # A sheet with a clip `idle`, or one picture, or a sheet and its `frame`
    body = "blue"                              # The frame of the card. `ground` is the colour behind the picture

A new kind of effect is a line in `Does`, one in `Isle::play`, and its words in `Card::text`, all in `src/rules.rs`.
Preview, foes and bots know it then. Give it a case in the test `rules`.

## A new duel

Copy a file in `assets/duels`. Its number says when it comes, and `1-mim.toml` tells what each line and letter is. Look
at it with `agentengine run --scene 6-name "until duel/turn == 0 --max 1500; step 60; shot"`. `agentengine check`
tells what is wrong in it. Then

    DUELS=200 cargo test odds -- --nocapture     # how often a beginner, an average and a good player win

For the usual difficulty 80 % for an average player in the first duel and 50 % in the last feel right. Too hard?
More `errs` for the foe, fewer cheap cards in its deck, or more land around `Y` on the island.

## Another look, another player

- **The deck** with which the player begins is in `assets/tune.toml`. Whose colour is which: `COLORS` and `LANDS` in
  `src/show.rs`, and the flags are `HOME` in `figure`, right there.
- **The table** is `assets/sprites/holm/table.webp`: any picture. Colours of the buttons: `settings.theme` in
  `src/state.rs`, with a file of `assets/ui`. Texts: `assets/menus.toml`.
- **Other beings**: `image` of a card. All of them come from `flat/platformer`; `agentengine kits flat` has more.
- **Another land**: a letter of `flat/board` in `rows`, and in `check` of `src/duels.rs`. What it does for beings is
  `likes` and `become_land` in `src/rules.rs`, and what the player reads of it `tells_of` in `src/show.rs`.
- **Squares instead of hexagons**: `form` of `Board` in `State::lay`, and `Isle::beside`.

## All is well when

    agentengine check && agentengine test                 # a few seconds: the rules, the odds, a whole duel with keys
    agentengine run --scene 3-quill "step 420; shot"      # then look at it
    agentengine playtest                                  # bots: crashes, dead ends, how long a duel takes
    agentengine critic                                    # what players would criticise. Small print in the hand is known

## Rules

- Tools: `.mcp.json`, `.cursor/mcp.json` and `.codex/config.toml` give an agent that starts here the same commands over
  MCP. Its program may ask once for permission. The command line does the same without them.
- `step` depends on the state and the commands alone: no clock, no chance but a `Random` that is part of the state.
- The rules are done with a move at once and tell it as `Told`. `State::queue` shows it one after the other, so nothing
  in `show.rs` may change `duel`.
- What a player does is a `Command`. Agents send the same: `send {play: {card: mouse, at: [4, 2]}}`, `send end`.
- `f32::sin` differs between computers. `agentengine_game::math::real::sin` does not.
- Pieces from `agentengine add` are in `src/kit`. Look there and in `agentengine kits` before you write a system
  yourself.
- `tests/pages.play` plays the pages with their buttons. The names of these come from `agentengine ui`.
- For players: `cargo run -- --export dist`.
