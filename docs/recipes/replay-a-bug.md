# How do I catch a bug so that it comes back every time?

<!-- words: bug, replay, record, proof that a level can be won, walkthrough, recording, reproduce, repro, debugging, crash, step through, breakpoint, debugger, time travel, rewind, determinism, deterministic, regression, save state, what happened -->

The same state and the same commands give the same game to the last bit. So a bug is caught as soon as you have the
commands: record them, and play them as often as you like, with more eyes each time.

```sh
agentengine record tests/stuck.replay "hold w; step 90; press space; step 60"
agentengine replay tests/stuck.replay
agentengine step 60 --watch world/player/transform/position,taken --every 5
agentengine log --since 100 --level warn
```

`--watch` prints a table of the values, tick by tick, which shows when it goes wrong. Save the moment before, change the
code, and go on from there with the new program:

```sh
agentengine save before
agentengine restart "load before; step 20; state world/player; shot --overlay physics"
agentengine try "set world/player/player/jump 3; press space; step 40"
```

`try` puts everything back afterwards.

A recording is also the proof that a level can be won. `Game::playtest` says what that is, as for the
[bots](playtest.md), and then `--won` keeps nothing else:

```text
agentengine record tests/first-level.replay way.play --won
agentengine test                                            tests/first-level.replay: won at tick 812
agentengine playtest --keep tests/first-level.replay        a bot finds the way, if it can
```

`agentengine test` says how each recording ends, and fails when one that was won is not any more. In a test of cargo that
steers with `play.press(..)`, `play.record_win("tests/first-level.replay")?` writes the same file.

Kept in `tests/`, the recording is a test: it fails when the game does anything
else than then, and `agentengine record --again` accepts a change that you wanted. For a crash `agentengine log` has the
place in the code and the last commands.

When two runs differ although nothing changed, something outside of the state decided: a clock, a `HashMap` that is
walked through, a `static`, `f32::sin`. `agentengine test` finds the tick, and `agentengine compare a.replay b.replay`
two runs.
