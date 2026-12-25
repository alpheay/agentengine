# How do two people play on one computer?

<!-- world: flat -->
<!-- words: two players, local multiplayer, co-op, coop, couch, second player, player 2, same keyboard, shared screen, PlayerInputManager, hotseat, split controls -->

Give the second one axes and actions of their own and a command that says who it is for. The keys that a new game gives
to the first player have to be shared out.

```toml
[entities.player-2]
at = [5, 3]
character2 = { corner = 0.25 }
shape2 = { form.capsule = { radius = 0.36, height = 0.96 }, fill = "#4d8de8", layer = 2 }
solid = {}
sounds = {}
second = { speed = 7, jump = 16 }
```

```rust
// At the end of `src/state.rs`:
/// Whom the second player moves.
#[derive(Clone, Reflect, Component)]
pub struct Second {
    pub speed: f32,
    pub jump: f32,
}
// In `types`:
types.add::<Second>();
// In `enum Command`:
Second { walk: f32, jump: bool },
// In `settings`:
let keys = &mut settings.bindings;
keys.axis("right", ["a/d", "pad left x"]).action("jump", ["space", "w", "pad south"]);
keys.axis("right 2", ["left/right"]).action("jump 2", ["up"]);
// In `controls`:
send.push(Command::Second { walk: input.axis("right 2"), jump: input.pressed("jump 2") });
// In `step`, with the other commands:
Command::Second { walk, jump } => {
    self.world.each::<(&Second, &mut Character2)>(|_, (second, character)| {
        character.walk.x = walk.clamp(-1., 1.) * second.speed;
        if *jump {
            character.jump = second.jump;
        }
    });
}
```

A and D move the red one, the arrows the blue one. `agentengine recipes camera-two-players` keeps both in the picture.
All gamepads count as one, so two people with two gamepads are not possible yet.

```sh
agentengine run "step 20; hold d; press right --for 30; step 30; release d; expect world/player/transform2/position/x > 5; expect world/player-2/transform2/position/x > 7; press up; step 12; expect world/player-2/character2/on_ground == false; shot"
```
