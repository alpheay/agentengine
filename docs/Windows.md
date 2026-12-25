# Windows

The engine is written on Macs. This page says what has to be proven on a PC with Windows, how to do it in one go, and
what only a person can judge there.

## Without a PC

```sh
sh tools/check-windows.sh        # compiler errors and warnings of the whole workspace, for Windows, on a Mac: 1 minute
```

It does not link and starts nothing. A mistake in C code shows only on Windows.

## On the PC

It needs Windows 10 or 11 with 64 bits, a card with Direct3D 12, 40 GB of free space, Git, [Rust](https://rustup.rs)
and the C++ part of the Visual Studio Build Tools, which Rust's installer offers. The version of Rust comes by itself.

1. On a Mac, at the commit that is to be proven, with nothing changed: `cargo run --release -p kits -- --prove ../mac`.
2. Copy the folder `mac` to the PC. Without its folder `games` it has a few megabytes.
3. On the PC, at the same commit: `cargo run --release -p kits -- --prove ..\pc ..\mac`.

It takes about an hour, most of it for compiling. For some seconds each, the games made from the starting points open
their windows. The answer is in `pc\report.txt`, one line for each step and each beginning with `good` or `BAD`, and
what every step said is in `pc\outputs`.

| Step | What it proves | Why it is in doubt |
| --- | --- | --- |
| `hashes` | Every scene and game of the pieces, played with the same keys for ten seconds, has the same state to the last bit | Another processor, and another library for sines. `math::real` has its own, and a test looks for calls of the other |
| `ember-replay` and others | Whole games recorded on the Mac go on in the same way | The same, for longer and with physics, crowds and animation |
| `ember-run`, `-shot`, `-quit` | The tool builds, starts, asks and ends a game, and nobody has to wait for a pipe that the game holds | Processes, pipes and locks of files work in another way |
| `shooter-new`, `-test` | A new game from each starting point compiles, and its tests pass | Paths with `\` and drives, ends of lines |
| `shooter-export`, `-player` | The program for players starts from another folder, with its icon and files | The linker of Visual Studio |
| `ember-picture` and others | Nothing: two cards never draw the same. Look at `pictures\*-difference.png` | Shaders go through another compiler |
| `software` | The tests of `gpu` and `render` pass without a card, on WARP | Remote computers have none |
| `tests` | All other tests | Everything above |

If hashes differ, find the first value that does. `agentengine -C kits run --scene level/halls "step 60; save there"` on
both computers makes two files, and `agentengine compare A B` names every value that is not the same.

## By hand

Nothing above can see, hear or feel. Ten minutes with one exported game, such as `pc\games\shooter-1\dist`:

- The window: drag it to a screen with another scale, make it smaller and larger, minimise it, full screen and back,
  Alt+Tab during a fight. The picture is never stretched, black or late.
- The mouse turns the view evenly, and is free again when the game pauses or loses the focus.
- Sound comes at the right moment and does not crackle, also after headphones were plugged in.
- A gamepad: sticks, triggers, the names of its buttons in the hints, and **rumble**, which has never run anywhere.
- The page with the keys: change one, restart the game, and it is still changed.
- `dist` on a second PC on which nobody has installed anything for developers: it has to start. Windows warns of an
  unknown publisher, because nothing here signs the program.
- `agentengine run --window` and `tune`: the panel with the sliders, and the files after `Save`.

## What was already found by reading

Each of these would have failed on the first PC, and none on a Mac: a new game got a path that cargo cannot read,
`run` kept its caller waiting until the game was over, recordings broke when Git changed the ends of lines, exported
games needed the runtime of Visual C++, and four places of the state asked the system for `hypot`.
