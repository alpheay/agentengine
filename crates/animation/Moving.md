# People that share their clips, walk everywhere and fight

What a graph and a few components do for a figure with arms and legs. A game with `agentengine-game` needs the scene
lines alone; `describe graphs` has a whole graph with every key.

## One file of clips for all

```toml
# assets/animations/fighter.toml
clips_from = "animations/person.glb"          # Or several. Each is read once, whoever plays its clips.
```

- The bones belong together by their names (`upperarm.l` is `UpperArm_L`), and proportions may differ. Figures with the
  same bones share one copy of the keys. A clip of the model itself wins over one of a file with the same name.
- If fewer than the most important bones fit, a fault names the file, the line and the bones that are missing.
- [tidy](Tidy.md) makes such files. A changed file counts while the game runs.

Eight characters with 76 clips, from their files to the first step: 30 ms and 8.4 MB of keys with a copy for each,
19 ms and 1.05 MB with one for all (`agentengine-render`, example `figures -- library`).

## In every direction

```toml
[parameters]
side = "told"                                 # Metres per second to the right, and to the front: the step of the game
ahead = "told"                                # writes them. Alone, `animator.set("side", 1.2)` does it.
[states.ground]
blend = "side"
blend_y = "ahead"
clips = { idle = [0, 0], walk = [0, 0.8], run = [0, 2], back = [0, -0.8], left = [-1.4, 0], right = [1.4, 0] }
pace = ["side", "ahead"]
```

`pace` with two names lets the steps be as long, as quick and in the direction in which the figure goes: the hips turn
for a way between two clips, and the feet are placed between those of the clips. Put the clips at lower speeds than
those that `tidy` prints for them. A slow walk is then a slower clip, and not one that is mixed with standing.

```toml
# In the scene
feet = { stay = true }                        # A foot that stands stays there, and catches up with a step.
turns = { at = "camera", ease = 0.2 }         # Looks where the camera looks. Or at = { entity = "wolf" } or a point.
```

How far low feet slide, in millimetres for each metre of the way, in 12 directions, for a character of KayKit
(`cargo run --release -p agentengine-animation --example slide -- GRAPH.toml MODEL.glb CLIPS.glb` measures yours):

| | clips alone | with `feet.stay` |
|---|---|---|
| 1.5 m/s and more | 6 to 82 | 0 to 19 |
| 0.5 m/s | 75 to 630 | 0 to 19 |
| half a turn on the spot in a second, in all | 1170 mm | 151 mm |
| start, 1.5 m/s for a second, stop, in all | 295 mm | 45 mm |

### On four legs

An animal has two more feet if their bones are called like the others with `fore` or `front`: `foot.l`, `foot.r`,
`forefoot.l`, `forefoot.r`, each with a shin and a thigh above and perhaps toes below. With `feet = {}` its body tilts
with the ground between the front feet and the hind feet, comes down as far as the straight legs need, and each foot
stands on its own piece of ground. `agentengine motion` looks at all four. Do not mix a walk with a trot or a gallop,
because the legs move in another order: give each a state of its own and let transitions change them.

## A fight

```toml
[states.strike]
clip = "strike"
once = true
then = "ground"
walk = 0                                      # What is left of the speed of its character. No jumps either.
[states.death]
clip = "death"
once = true
stays = true                                  # Nothing leads out but a transition `from = "death"` or `stand_up`.
[clips.strike]
windows = { hit = [0.3, 0.45], cancel = [0.6, 1.0] }
[[transitions]]
from = "strike"
to = "ground"
when = "cancel and ahead > 0.5"               # Cut short, but only late.
```

```rust
# use agentengine_animation::Animator;
# use agentengine_core::Vec3;
# let (mut own, mut other, push) = (Animator::default(), Animator::default(), Vec3::FORWARD);
if own.is_in("hit") {
    // Whoever is near and was not hit by this blow. The event `hit.end` ends it, also if something cuts it short.
    own.pause(5); // Both stand frozen for five steps, with their characters,
    other.pause(5).flinch(push, 1.0); // and then the chest gives way to where the blow pushes.
}
other.play_once_on("arms", "block", 0.1); // A layer of the graph, or the name of a bone.
```

- `step.freeze(&mut world, 4)` of `agentengine-game` stops the whole world, `Flash::new(Color::WHITE, 8)` as a
  component lets somebody shine for a moment.
- `pitch = "aim"` in a state bends spine, chest and head by that many degrees up. With `aim = "told"` they point at
  what `turns.at` names. A layer of the arms can have it too.
- `steady = true` in a layer: arms that strike or aim go where their clip goes, while the legs run to the side.
  `during = ["ground", "jump"]`: hands that hold a rifle let it go where another state of the whole body needs them.
- `attached = { bone = "hand.r", second = "hand.l", second_at = [0, -0.25, 0] }` holds a long axe with both hands.
- `spans = { bone = "hand.r", to = [0, 0.8, 0], rest = [0, 0, 0.1], during = "aim", stretches = true }` on a part of a bow is
  one half of its string: from the hand to the end of the bow. Without `rest` it is only there while the figure aims.
- `animator.pause`, `flinch` and `play` do nothing to somebody who is `down`.
- `step.movement(&world, hero, "hurt_hard")` of `agentengine-game` is `None` if a figure has no such state or clip, and
  else tells its layer, length and windows. `step.bone(&world, hero, "hand.r")` is where a bone is.

## Other proportions

`build = { height = 1.1, width = 0.9, head = 0.8, arms = 1.1, legs = 1.2 }` beside the `animator`, compared to the
model. Clips, held things and goals go on working, the feet stay on the ground, and steps get longer with the legs. A
sword keeps its size. A hat, a beard or eyes say `attached = { bone = "head", grows = true }`, and fit the new head.

100 characters in all directions: `animate` 0.06 ms and the poses 0.24 ms on one thread of an Apple M5 Pro.
