# How do I write a state machine for an enemy?

<!-- world: flat -->
<!-- words: state machine, FSM, finite state machine, states, idle, patrol, attack, AI, behaviour tree, behavior tree, AnimationTree, enemy, brain, transitions, switch -->

An enum with the numbers that each state needs, in a component, and one `match` that returns the next state. Impossible
states cannot be written down, and everybody sees with `agentengine state` what an enemy is doing.

```toml
[entities.slime]
at = [9, 2.4]
character2 = {}
shape2 = { form.capsule = { radius = 0.4, height = 0.8 }, fill = "#5fce6f", layer = 2 }
solid = {}
slime = { mood.sleep = { left = 60 } }
```

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Slime {
    pub mood: Mood,
}
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Mood {
    Sleep { left: u32 },
    Walk { left: u32, side: f32 },
    /// It has seen the player and gets ready to jump at it.
    Crouch { left: u32 },
}
// In `types`:
types.add::<Slime>();
// In `step`, before the physics:
let player = self.world.find("player").and_then(|who| self.world.get::<Transform2>(who)).map(|place| place.position);
self.world.each::<(&Transform2, &mut Slime, &mut Character2)>(|_, (place, slime, character)| {
    let way = player.map_or(99., |player| player.x - place.position.x);
    character.walk = Vec2::ZERO;
    let next = match slime.mood.clone() {
        Mood::Sleep { left: 0 } => Mood::Walk { left: 90, side: 1. },
        Mood::Sleep { left } => Mood::Sleep { left: left - 1 },
        Mood::Walk { .. } if way.abs() < 3. => Mood::Crouch { left: 30 },
        Mood::Walk { left: 0, side } => Mood::Walk { left: 90, side: -side },
        Mood::Walk { left, side } => {
            character.walk.x = 1.5 * side;
            Mood::Walk { left: left - 1, side }
        }
        Mood::Crouch { left: 0 } => {
            character.jump = 8.;
            character.velocity = Vec2::new(way.signum() * 5., 8.);
            Mood::Sleep { left: 90 }
        }
        Mood::Crouch { left } => Mood::Crouch { left: left - 1 },
    };
    slime.mood = next;
});
```

The slime sleeps for a second, walks to and fro, and jumps at the player who comes near. Such an enemy is tested by
setting its state: `set world/slime/slime/mood {"crouch":{"left":1}}`.

```sh
agentengine run "step 30; expect world/slime/slime/mood == sleep; step 60; expect world/slime/slime/mood == walk; shot; set world/player/transform2/position [7, 3]; until world/slime/slime/mood == crouch --max 200; step 40; expect world/slime/slime/mood == sleep"
```
