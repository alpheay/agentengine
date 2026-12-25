# Lantern

![Lantern](picture.jpg)

Carry a flame through two levels at night, and light the beacon at the end of each. A flat game with pixel art, made by
an agent in twenty minutes with nothing but the documentation of the engine. The rules are one file,
[`src/state.rs`](src/state.rs).

```sh
cargo run                                      # play: A and D, Space jumps, Shift dashes, or a gamepad
agentengine run "send play; step 60; shot"     # look, in this folder
agentengine test                               # tests/win.play wins both levels
```

What to look up here:

- How a jump feels right: a button that is let go early, a jump just after an edge or just before the ground
  ([`src/state.rs`](src/state.rs)), with all numbers in [`tune.toml`](tune.toml), which the running game reads again.
- Levels as [scenes](assets/scenes) of [prefabs](assets/prefabs), with a sky and lights that both include, tile maps
  with terrains, and parallax.
- [`dials.toml`](dials.toml): the nine values worth trying out by hand. F1 in the window, or `agentengine tune`, has
  a slider for each and writes what is saved into the file that it comes from.
- Lamps with shadows, flames that flicker, and [effects](assets/effects) for a dash, a landing and a death.
- A title, a pause, the best time, and an interface for mouse, keys and gamepad.
- Enemies that patrol and charge, one that light attracts, a lift that carries, keys and doors, places to come back to.
- Pictures that a program draws: `python3 art/draw.py` writes every image and its sheet.
