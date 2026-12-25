# How do I test my game, and compare a picture with an older one?

<!-- words: test, testing, unit test, play mode test, Test Framework, GUT, gdUnit, screenshot, screenshot test, picture, golden image, compare images, regression, automation, assert, expect, CI -->

A file `tests/NAME.play` is a script with expectations: the same steps as on the command line, each file in a game of
its own. `agentengine test` runs them all, with the tests of cargo and the recordings.

```text
# tests/gate.play
start --scene main --seed 5
until world/player/character/on_ground
send walk x=0 y=1 --for 60
expect world/player/transform/position/z < 3
expect menu == false
```

The values of the state prove what a game does better than any picture, and they never differ. For how something looks,
take a picture of the same moment before and after a change, and compare them:

```sh
agentengine run "step 60; shot before.png"
agentengine restart "step 60; shot after.png"
agentengine compare before.png after.png --out different.png
```

`compare` tells how many pixels differ and where, and draws them red. Pictures of one moment are equal to the last pixel
on one computer, and nearly so on another graphics card. In Rust it is `Play::<State>::new(1)?`, then `press`, `step`,
`get`, `shows("Score 1")` and `shot("menu.png")`, as in the test at the end of `src/state.rs`.

```sh
agentengine test gate
agentengine motion "hold w; step 90" --check
agentengine critic --check
```
