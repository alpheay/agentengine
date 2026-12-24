# Skirmish

Three pieces against three on a small board. Each turn you walk and play cards for energy, and what the other side is
going to do is shown before you end the turn. A game of rules, made by an agent with nothing but the documentation of
the engine. Begin with [`src/rules.rs`](src/rules.rs), which knows nothing of pictures.

```sh
cargo run                                              # play with the mouse, the keys or a gamepad
agentengine run "scene meadow; step 120; shot"         # look, in this folder
agentengine test                                       # the rules, the computer player, and tests/turn.play
```

What to look up here:

- Rules apart from everything else: an act changes a battle at once and tells in events what happened, and the board
  shows one after the other ([`src/rules.rs`](src/rules.rs), [`src/show.rs`](src/show.rs)).
- All cards, pieces and boards in one file, [`cards.toml`](cards.toml), which the running game reads again.
- A computer player that tries its turn on copies of the battle ([`src/mind.rs`](src/mind.rs)).
- Taking back a move, a preview of what a card would do, and a lesson for the first turn.
- Pages for mouse, keys and gamepad: a hand of cards, tooltips, settings, sizes of text ([`src/pages.rs`](src/pages.rs)),
  with their looks in [`theme.toml`](theme.toml).
- Pictures from shapes alone, without one image file ([`assets/prefabs`](assets/prefabs)).
