# Tuning by hand

Whether a jump feels right is something that a person says best. Press F1 in the window of a game, or call
`agentengine tune`: sliders appear over the game, which goes on. What is changed counts at once, and `Save` writes it to
the place where it comes from.

## For an agent that wants to know

Write the few values worth trying out into `dials.toml`, beside `Cargo.toml`. The person sees them first, and not three
hundred fields.

```toml
ask = "Run, jump over the first gap and dash. Does the hero feel light and still exact?"

[[dial]]
name = "Run speed"
path = "tune.toml/run"
min = 3
max = 12
unit = "m/s"
hint = "Watch whether you still stop where you want."
group = "The hero"

[[dial]]
name = "Reach of the lantern"
path = "hero.lantern/light/range"      # `hero` is a prefab here, so this counts for all that are made from it.
```

Then `agentengine tune`. It opens a window, and a game that ran without one goes on in it from the same situation. Tell
the person what to try out, and read afterwards what came of it:

```sh
agentengine tune --changes
saved: tune.toml/run 6.6 -> 7.4  tune.toml:4
not saved: hero/jumper/height 2.2 -> 2.8  assets/prefabs/hero.toml
```

`--json` gives the same as data, and `.x/tune/changes.json` has it after the game has ended. Other steps do what the
panel does: `tune PATH VALUE`, `tune --list PATH`, `tune --undo`, `tune --compare`, `tune --save`. `agentengine help
tune` tells about all of them. `set` changes a value too, but no file learns of it.

## For the person

| | |
| --- | --- |
| **Dials** | What `dials.toml` offers |
| **Entities** | Everything in the world, with a search. The round button chooses one with a click on the picture |
| **Files** | Tuning tables, effects, graphs, music, decals and the clips of images |
| **1 changed** | What was changed, where it goes, and who is meant if several get it from the same place |

- Point at a value to read what it does. This is the comment of the field in the code, or the one in the file.
- An orange mark is on what was changed, and the line on the slider is where it was. The arrow beside it brings the
  value back. `Before`, or F4, shows how all was, and once more how it is now.
- The keys go to the game while nobody writes into a field. F2 gives them to the panel, and the gamepad too: the arrows
  move and change, Escape gives them back. Both sticks pressed together open the panel without a keyboard.
- A game that holds the mouse gets it back with a click on the picture, and F2 frees it.
- The button with the two bars stops the game. The arrow puts the panel on the other side.
- What was not saved is still there the next time, behind `Bring back`.

## Where it goes

| The value comes from | `Save` writes |
| --- | --- |
| A scene or a prefab | Into that file, at that line. Comments, order and form stay |
| A prefab that several share | Nothing, until somebody has said whether all are meant or only this one |
| A `$name` of `values.toml` | The same question: the name, or only this place |
| A `Tuning`, an effect, a graph, music, a decal | Into that file |
| The code | Nothing. The panel names file and line, and how the line would read. `Copy` takes that along |

A value stays between `min` and `max` of its field, and the slider goes from one to the other. Without them it finds a
range around the present value, and goes further once it was let go at its end. So tell them in the code, with a
comment:

```rust
use agentengine_game::prelude::*;

#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
struct Jumper {
    /// How high it gets, in metres. The walls of the first level are 2 metres high.
    #[reflect(min = 0.5, max = 6.0)]
    height: f64,
    /// Seconds after an edge in which a jump still counts.
    #[reflect(min = 0.0, max = 0.4)]
    grace: f64,
}

fn settings(settings: &mut Settings) {
    settings.tune_key = "f6".into(); // "" for none at all. A game that uses F1 itself keeps it.
    settings.tune_exported = true;   // Also in a build for players, where it writes nothing.
}
```

## Recordings

The panel changes the state from outside, as `set` does, so no command says it. If somebody tunes during a recording,
`record stop` and `replay` name the tick from which on it proves nothing. Save first, and record then. A panel that is
open and changes nothing makes no difference to a recording.
