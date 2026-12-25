# Sound

A game sounds without files: `describe assets` lists the sounds of the engine, and a file of the same name in `assets`
takes the place of one. All that is below is off until a scene or a game asks for it. Nothing of it is in the state, and
no recording depends on it. `inspect` tells what is heard: from where, how loud, how muffled, in which room.

## In a scene file

```toml
[entities.sky]
room = { kind = "forest" }                         # The whole scene, as it has no size.
hearing = {}                                       # What is behind a wall is muffled.
music = { name = "forest", heat = 0.3 }            # assets/music/forest.toml, or a single file.

[entities.hall]
at = [20, 3, 0]
room = { size = [18, 6, 26], kind = "hall" }       # The smallest room counts where several are.

[entities.floor]
mesh.box.size = [18, 0.2, 26]
solid = {}
surface = "wood"                                   # Whoever has `sounds` walks here with `step-wood`.
```

| | |
| --- | --- |
| `room` | Whoever hears is in it, and a sound has the echo of the place where it is. From one to the next it goes smoothly, `edge` metres wide. Kinds: `small_room`, `hall`, `cave`, `cathedral`, `forest`, `street`, `metal_corridor`, `underwater`. A larger `size` sounds longer, `decay` says how long in seconds |
| `hearing` | A few rays of the physics go from the ear to each sound that is near and loud enough. Behind something solid it is dull and quieter, beside a door less so. Where no `room` is, the distances to the walls tell how large the place is. `ear = "player"` is for a camera that is not where the player is. For all scenes of a game: `settings.hearing = Some(Hearing::default())` |
| `surface` | For steps, jumps, landings and hits: `step-wood`, `jump-wood`, `land-wood`, `thud-wood` if there is such a sound, or else the plain one. The engine has steps on wood, stone, metal, grass, sand, snow and water |
| `sound`, `sounds` | One that goes on, and those of steps, jumps, landings, hits and events of an animation |

**Several files for one name.** `bark` is `bark.ogg`, or `bark-1.ogg`, `bark-2.ogg` and so on. They take turns by
chance, none comes twice in a row, and the order is the same in each run.

## Music in layers

`assets/music/forest.toml` lies beside its files. They have the same length and run on the same sample.

```toml
tempo = 96                    # Changes to another piece wait for the next bar.
beats = 4
fade = 1.5                    # Seconds in which a layer comes and goes.
duck = 0.5                    # How much it gives way to loud sounds and to speech.

[layers.calm]
file = "forest-calm.ogg"
[layers.drums]
file = "forest-drums.ogg"
heat = [0.3, 0.6]             # Begins at 0.3, and is all there from 0.6 on.

[stingers]
found = "found.ogg"
```

`describe music` has all keys. In code, for a game that decides about it in a step:

```rust,no_run
# use agentengine_game::prelude::*;
# fn step(step: &mut Step<()>, danger: f32, at: Vec3) {
step.music("forest");              // Each tick or once: the piece that plays goes on. `step.silence()` ends it.
step.heat(danger);                 // From 0 to 1. The layers fade.
step.stinger("found");             // On the next beat.
step.speech("greeting.ogg", at);   // Music with `duck` gives way.
# }
```

A `music` in the scene wins over `step.music`. Players have a volume for music, sounds and speech, see
[Player.md](Player.md).

## What it costs, and how it is tested

Nobody has to listen. The tests of `agentengine-audio` render blocks and measure: the decay time in three bands for each
kind of room, how much a wall takes from low, middle and high tones, that layers begin on the same sample, that a piece
begins on the bar, the largest step between two samples while something changes, and that the callback never asks for
memory. The tests of `agentengine-game` do the same with a level of real colliders.

On an Apple M5 Pro a block of 512 frames has 10.7 ms. With 64 voices, all behind walls and in two rooms, it takes 0.6 ms.
`hearing` costs up to 160 rays a picture (`rays`), and what is left over waits for the next one.

Many loud sounds at once do not crackle: what would be louder than a loudspeaker can be is turned down for a moment, all of
it together. Whatever stays below that comes out as it is.

## What it does not do

- Two rooms are heard at once, the one of the ear and one more. A third one fades in when one of them has faded out.
- A sound does not come through the door: it stays in its direction and only gets louder beside the opening.
- No Doppler effect, and no filters of your own from a scene file.
