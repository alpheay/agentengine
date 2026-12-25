# agentengine-animation

Moves the bones of models: clips, cross-fades, blend spaces, state machines, layers, events, root motion and
hands and feet that reach for something. It is a part of the state: no clock, no graphics card, and the same
steps give the same poses on every computer. `agentengine-render` bends
the meshes, see [Models and figures](../render/Figures.md).

```rust
use agentengine_animation::{Animator, Library, Poses, animate, play};
use agentengine_core::Vec3;
use agentengine_world::{Transform, World};

# fn main() -> agentengine_core::Result<()> {
let library = Library::with_mannequin(); // Or `library.add("fox.glb", &model)`.
let mut world = World::new();
let player = world.spawn("player");
world.with(player, Transform::default()).with(player, Animator::playing("mannequin", "idle"));

play(&mut world, player, "run", 0.2)?; // Cross-fade in 0.2 s.
animate(&mut world, &library, 1.0 / 60.0); // In each step.

let animator = world.get_mut::<Animator>(player).unwrap();
animator.play_once("jump", 0.1); // Then back to `run`.
animator.play_once_on("shoulder.r", "wave", 0.2); // Only this bone and those below it.
animator.reach("hand.l", Vec3::new(-0.3, 1.2, -0.4)); // `release("hand.l")` lets go.
animator.look_at("head", Vec3::new(2.0, 1.5, -5.0));

let mut poses = Poses::new(); // Belongs to the picture.
poses.update(&world, &library); // After each step.
let shown = poses.figure(player, 0.5).unwrap(); // Between the last two steps, for the renderer.
assert_eq!(shown.matrices.len(), library.rig("mannequin").unwrap().show(&poses.pose(player, 1.0).unwrap()).matrices.len());
# Ok(())
# }
```

## A graph as data

`library.add_graph("hero", "hero.toml", text)?` and `Animator::with_graph("mannequin", "hero")`. The game sets
parameters: `animator.set("speed", 3.0).set("grounded", true).trigger("jump")`.

```toml
start = "ground"
[parameters]
speed = 0.0
grounded = true
jump = "trigger"                              # On for one step.
[states.ground]
blend = "speed"
clips = { idle = 0, walk = 1.4, run = 4 }     # With `blend_y` too: { left = [-1, 0], ahead = [0, 1] }
pace = "speed"                                # Metres per second. Steps follow, so feet do not slide.
[states.jump]
clip = "jump"
once = true
then = "ground"                               # Or "none" to end a layer.
[[transitions]]                               # The first whose condition holds is taken.
to = "jump"                                   # Without `from` from every state.
when = "jump and grounded"                    # Also `time > 0.5` and `finished`.
fade = 0.1
[layers.aim]                                  # States name it with `layer = "aim"`.
mask = ["chest", "!upper_arm.l"]              # `additive = true` adds how the clip moves to what is below.
steady = true                                 # Looks where its clip looks, however the legs below turn the hips.
during = ["ground", "jump"]                   # Only while the whole body is in one of these states.
[clips.walk]
events = { footstep = [0.04, 0.54] }
root = "lock"                                 # "move" moves the entity, "keep" shows the way.
[figure]                                      # For a file in centimetres that faces +Z.
scale = 0.01
turn = 180
```

- `Graph::parse` tells all faults with their lines, `library.check(model, graph)` what the model does not have.
- `events(&world)` lists what happened in the last step, `animator.has_fired("footstep")` asks one figure.
- `Feet` with `plant_feet(&mut world, &library, seconds, ground)` puts feet on slopes and stairs.
- `attach_to_bone(&mut world, sword, player, "hand.r")?` lets a figure carry something. Without a dynamic
  `Body`: that would go on falling, faster and faster, while `animate` puts it back.
- [People that share their clips, walk everywhere and fight](Moving.md): `clips_from` for one file of clips for all,
  `pace` with two names, `feet.stay`, windows in which a blow hits, pauses, death, aiming, both hands, `build`.
- [tidy](Tidy.md) makes small files with few keys out of what artists and their tools leave.
- `library.add_clips("hero.glb", "run.glb", &model)?` takes clips for one model alone.
- `describe(&model)` is a model in words, `review` what is wrong with it and a fix. `overlay` draws bones and names.
- `mannequin()` is the figure of the engine: `idle`, `walk`, `run`, `jump`, `fall`, `wave`. Bones are `hips`,
  `spine`, `chest`, `neck`, `head`, and with `.l` or `.r` `shoulder`, `upper_arm`, `forearm`, `hand`, `thigh`,
  `shin`, `foot`, `toe`. `cargo run -p agentengine-animation --example mannequin` makes the file.

An agent reads and writes the same by path: `player/animator/state` to `"run"`,
`player/animator/parameters/speed`, `player/animator/playing/*/weight`, `player/animator/problem`.

## Rules

- `Animator` holds names and times and no poses, so it saves exactly. The `Library` is no part of the state.
- What fades keeps running below what is new. Clips on foot (`walk`, `run`, ...) share one phase.
- A wrong name never stops a figure: `problem` says what is wrong, and the rest goes on.
- Events come from the newest state alone, each exactly once, however long a step is.
- Order in a pose: states, layers, `[figure]`, `build`, aim, blows, feet, looks, long chains, then what
  reaches, and the second hand on a thing.
- Call `animate`, then `plant_feet`, then `Poses::update`. A game adds the components with `types(&mut types)`.

Apple M5 Pro, 1,000 mannequins that blend two clips: `animate` 0.14 ms, `Poses::update` 0.4 ms on all threads,
`Poses::figures` 0.3 ms. Reading the `.glb` takes 0.9 ms. The example `figures` of `agentengine-render` measures.
