# What is different from Unity, Godot and Unreal?

<!-- words: BeginPlay, how does it begin, thinking, concept, concepts, architecture, difference, different, differs, MonoBehaviour, Update, _process, _physics_process, Tick, Start, Awake, _ready, GameObject, script, editor, inspector, lifecycle, beginner, first steps, overview, ECS -->

There, a game is many objects that each run a script. Here it is one value, one function that takes it a sixtieth of a
second further, and files that say what stands where. Nothing runs by itself, so everything can be read, set, tested and
played again from the command line.

**State.** `struct State` in `src/state.rs` holds the whole game: the `World` with its entities, the physics, and your
own fields such as `coins: u32`. There are no scripts on objects and no singletons. What one entity knows is a
component, `#[derive(Clone, Reflect, Component)] pub struct Hurt { pub left: u32 }`, and what the game knows is a
field. Because nothing lies elsewhere, saving, loading, undo and going on after a new build work without any code of
yours.

    agentengine state                                   # an outline of all of it
    agentengine set world/player/transform2/position/x 4

**Step.** `fn step` is `Update` and `_physics_process` in one, and the only one. It runs 60 times in a game second,
however fast the computer is, so there is no `deltaTime`: a speed is metres a second times `step.seconds`, and waiting
is a number of ticks that counts down. The order is the one you write. What all enemies do is one loop:
`self.world.each::<(&mut Transform2, &Enemy)>(|who, (place, enemy)| ..)`. A game with the same seed and the same
commands gives the same result to the last bit, as long as `step` asks no clock and no chance but a `Random` in the
state.

**Commands.** `step` never asks for a key. `fn controls` turns keys, mouse and gamepad into `Command`s, and `step` gets
those. An agent, a test, a recording and a player so do the very same thing:

    agentengine do "send jump; step 20; state world/player/transform2; shot"

**Ui.** `fn ui` says in every picture what is on the screen now: `if ui.button("Play").clicked() { ... }`. There is no
tree of widgets to keep up to date and no event to connect; what it does to the game is again a `Command`.

**Playback.** Pictures come between two ticks, and `step` does not know about them. What only looks like something, such
as figures that walk, sparks, a camera that follows or a sound, belongs to the scene or to the playback: say
`step.effect(..)` or `step.sound(..)` once, and never count for it.

**Scenes.** `assets/scenes/main.toml` is what the editor would write, in a form that you write: `[entities.crate]` with
its components. A running game takes a change over at once. `agentengine describe` lists the components and what each
can, and `agentengine check` finds a wrong name with the nearest right one.

**Look, instead of guessing.** The game stands still until you say `step`, and every question has an answer without a
window: `state` for values, `shot` for a picture, `inspect` for what is in it, `log` for what happened, `trace` for why
a key does nothing, `motion` for what trembles, `critic` for what players would say.

What there is not: an editor, scripts that load while the game runs (a build takes seconds, and `restart` goes on
where the game was), networking, split screen, and more than one gamepad.
