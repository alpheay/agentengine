# Recipes

One file for one question that somebody has who makes a game: the lines for the scene and the code, where they belong,
and how to see that it works. `agentengine recipes` lists them, `agentengine recipes door key` finds the one that
answers some words, and `agentengine recipes locked-door` prints it. They belong to the engine that a game uses, as the
[pieces](../../kits) do, so they fit it and need no network.

[unity-and-godot.md](unity-and-godot.md) is the table of what others call it, and [thinking.md](thinking.md) tells what
is different here.

## All of them are tested

`cargo test -p recipes` puts the lines of every recipe into a copy of the game that `agentengine new` writes, at the
places that they name, plays the script of the recipe, and wants what the script expects and no fault or warning in the
log. So a change of the engine cannot break a recipe without notice. `proof` is that program: `build.rs` puts the games
together, `src/proof.rs` plays them. Building it takes 20 seconds after a change, playing all of them a few.

    cargo test -p recipes locked_door                  # one
    PICTURES=/some/folder cargo test -p recipes        # and a picture of each, taken where its script says `shot`

## How one is written

```text
# How does a door open only for whoever has the key?         The question, as somebody would ask it

<!-- world: space -->                                         Only when it needs that; else it is tried in a flat game
<!-- words: lock, keycard, OnTriggerEnter -->                 What others call it. The search looks here first

First `agentengine add level/doors`. Two sentences: ...       The idea, and what to look out for
```

Then the lines, in blocks:

- `toml` belongs to `assets/scenes/main.toml` of the new game, and is added to what is there. A line
  `# In assets/prefabs/coin.toml:`, with the path in backticks, names another file, and
  `# In place of the old one:` before an entity takes the old one out first.
- `text` with such a first line is a file that is no TOML, such as a talk.
- `rust` belongs to `src/state.rs`. A comment before the lines names the place, and the build ends with the known ones
  when it is another:

  | Place | |
  | --- | --- |
  | ``// At the top of `src/state.rs`:``, ``// At the end of `src/state.rs`:`` | `use`, types of the recipe |
  | ``// In `struct State`:``, ``// In `Ok(Self { .. })` of `new`:`` | a field, and how it begins |
  | ``// In `new`, before `Ok(..)`:`` | what is made at the start |
  | ``// In `enum Command`:``, ``// In `step`, with the other commands:`` | a command, and what it does |
  | ``// In `settings`:``, ``// In `controls`:`` | a key, and which command it gives |
  | ``// In `step`, before the physics:``, ``// In `step`, after the physics:`` | what happens in every tick |
  | ``// In `ui`:``, ``// In `types`:`` | what is on the screen, components of the recipe |
  | ``// In `impl Game for State`:`` | another method of the game |
  | ``// In place of `let walk = ..`:`` | instead of this line, or of the block that begins with it |

- `sh` with `agentengine run "..."` is the proof. It needs an `expect` or an `until`, and has one `shot` where there is
  something to see. More than one such line is allowed, each with a new game. With `let` and `$x` the script stands in
  single quotes, because a shell takes `$x` for its own between double ones.

Rules:

- 10 to 40 lines of code. What gets longer is a piece for `kits`, and the recipe says how to use it. Only the two
  `ten-things` are longer: `new` writes their lines into `AGENTS.md` of a bare game.
- Whoever does nothing else than paste has a game that works. No `..` in the code, nothing left to the reader.
- A recipe that a finished piece makes shorter begins with ``First `agentengine add NAME` ``. One that needs none names
  the pieces that do more, at the end.
- Numbers that somebody will want to change have a name or a comment. No clock, no `f32::sin`, no chance but `Random`.
- A page without code, such as `thinking`, is only read. Its lines of `agentengine` are tested to be ones that exist.
