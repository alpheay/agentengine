# How the pieces fit

Agent Engine is made for a loop: an agent edits, builds, runs, looks and decides. Everything here serves to
make that loop short, and to make its answers few and exact.

## Principles

1. **One round is one command.** Build, run to a point, read values and take a picture in a single call.
2. **Text in, text out.** Scenes, prefabs, effects, themes and tuning are TOML files that can be written,
   compared and reloaded without a program. Answers are short: an agent pays for every line it reads.
3. **Nothing is hidden.** What a game holds can be queried by path, and so can what the engine adds to it:
   bodies, animations, paths, widgets. `describe` explains it without the source.
4. **The same input gives the same state**, on every computer. So a bug is a file, and a test is a recording.
5. **An error says where, what and how to go on.** It names the closest name that exists, and lists all
   problems of a file at once.
6. **No window needed.** Everything can be tested without one, faster than real time.

## Layers

| Layer | Crates | Rule |
|---|---|---|
| State | `core`, `sim`, `reflect`, `world`, `physics`, `nav`, `land`, `animation`, `scene` | No graphics card, window or clock. Deterministic |
| Picture and sound | `gpu`, `render`, `canvas`, `ui`, `sprite`, `particles`, `audio` | Reads the state and never changes it |
| Program | `platform`, `assets`, `remote`, `game` | The loop, input, files and the socket |
| Tools | `cli`, `testkit` | Work with every game that is built on `game` |

`animation` computes poses in the state layer, because a hit can depend on them. `ui` and `particles` are
picture: a click becomes a command, and only the command changes the state.

## State

- State is one struct that derives [`Reflect`](../crates/reflect). Its world, physics and random numbers are fields.
- Entities carry components, [`Reflect` + `Component`](../crates/world). A component is plain data. What a library
  needs beside it, such as the body handle of a physics engine, belongs to the library and can be rebuilt
  from the components.
- A system is a function that the step calls, with the world and what else it needs as arguments:
  `physics.step(&mut world)`. There is no scheduler, so the order can be read in the step.
- Libraries offer `fn types(&mut Types)`, which adds their components.
- Trigonometry comes from `core::math::real`. Collections have a fixed order. Threads only through
  `core::jobs`, where the result does not depend on them.

## Files

- TOML, with the names of components and fields as in the state. A component in a scene file looks like the
  one that `state` shows, and `set` takes the same.
- Lengths are metres, Y is up, -Z is forward. In flat games Y is up too. Angles in files are degrees.
- Reading is strict: see `Reader` in `reflect`. Problems are `Fault`s with file and line.
- A changed file is taken over while the game runs. With a mistake in it, the last good version stays.

## Pieces

What many games need but not all, such as a knight, a camera or a way to change the level, is no crate. It is a piece in
[kits](../kits): text, code and small files that `agentengine add` copies into a game, where they can be read and
changed like all the rest. So the engine stays small, a game pays only for what it took, and an agent changes a piece
instead of working around it. The pieces come with the engine that the game has, and a hash of each file tells later
what is still as it was copied, so only that is brought up to date. No crate knows the pieces; one program in `kits`
plays and tests them all.

What is too short for a piece, or shows how pieces and code go together, is a recipe in [docs/recipes](recipes): one
question with the lines to copy and their places. `agentengine recipes` finds them in the engine that a game has, by our
words and by those of other engines. A test puts each into a new game and plays what it promises.

## Pictures

- A picture is drawn from the state alone. Two pictures of one tick are equal.
- Libraries that have something to show offer an overlay: lines and labels on top of a picture, such as the
  shapes of the physics or the path of a walker. An agent sees with it what it could only guess otherwise.
- After loading nothing compiles a shader.
