# Kits

Finished pieces that a game can take: characters, movements, cameras, materials, levels, sounds, systems and whole
starting points. `agentengine add character/knight` copies one into a game. From then on it belongs to the game, and
everything in it can be changed.

```sh
agentengine kits                      # all pieces, one line each
agentengine kits sword fight          # those that fit these words
agentengine kits character/knight     # what it is, its picture, what it costs, how to use it
agentengine kits --sheet character    # the pictures of a group in one picture
agentengine add character/knight      # copy it, and what it needs
agentengine new hold --start shooter  # a new game from a starting point
```

`add` copies from the engine that the game already uses, whether that is a folder, a submodule or an address of Git, so
a piece always fits and nothing is downloaded. It tells what it copied and how to use it. `add` without a name brings
the pieces of a game up to date with its engine. What the game has changed stays as it is and is named, unless `--force`
says otherwise. To take a piece out, delete its files and call `add`. A game keeps the list of its pieces in
`kits.toml`, their modules in `src/kit.rs`, and who made the files of others in `CREDITS.md`, which its players get too.

No crate of the engine depends on this folder. A game that adds nothing does not notice it.

How a piece is built, what its `kit.toml` says and how to work on one is in [Making.md](Making.md).

## Rules

- **Excellent or absent.** Look at it in real pictures, from near and far, in motion and beside the other pieces.
- **Useful without reading its source.** `about` and `use` are enough for somebody who has never seen it. `use` is
  complete: the lines of the scene, and each line of code with the place where it belongs.
- **One family.** Pieces of one group fit each other in scale, colours, light and names. A person is 1.8 metres high, a
  cell of a level is 3 metres wide, half a cell 1.5 metres, a storey 3 metres high. Models stand on y = 0 and look to
  -Z. [tidy](../crates/animation/Tidy.md) turns, scales, cleans and compresses a model of somebody else.
- **The same movement has the same name** in the graph of every person, animal and robot: `strike`, `hurt`, `die`.
- **Prefabs know only components of the engine,** so that a figure or a wall works without the code of any piece.
- **Changeable.** Colours, proportions and numbers are values in text files, with a comment that says what they do.
- **No two pieces copy to the same path,** and none to one of a new game, such as `assets/prefabs/crate.toml`. Name
  files after the piece: `assets/prefabs/knight.toml`.
- **Tried by its own words.** Make a new game, `add` the piece, paste what `use` says, and look at it.
- **Code** is written like that of the engine: plain components with `Reflect` and `Component`, `pub fn types`, and
  functions that `step` calls. It depends on the state and the commands alone. Other pieces are at `super::name`. Tell
  what happened in the return value, so that the game can answer. Nothing panics on a missing entity. `Color::hex` takes
  `0xRRGGBBAA`, with the last two for how opaque it is.
- **Small.** Only finished, compressed files: Ogg for sound, WebP or JPEG for pictures, one GLB for a model. Never a
  whole pack. The folder stays below 150 MB for good, because Git keeps every version.
- **Free.** Files of others are CC0. Read the licence on the page of the author, and write down where, who and when.
- **Proven.** `cargo test -p kits` compiles every piece, loads its scenes, plays them and looks for faults.

## Test

```sh
cargo test -p kits            # every piece: valid, free, small, loads, plays, twice the same
cargo test -p kits health     # one of them
```
