# Another game on this board

<!-- ROAD { -->
For a duel, a skirmish with cards or a single battle nobody has to understand the road. `sh without-road.sh` takes it out:
it deletes `src/road.rs`, `src/dice.rs`, `assets/road.toml` and `assets/gifts`, and every line that is marked with `ROAD`.
What stays is a whole game of single battles, without a warning, and all that is said below and in `AGENTS.md` still holds.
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
