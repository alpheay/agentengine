# How do I make a conveyor belt, or ice and mud?

<!-- world: flat -->
<!-- words: conveyor belt, conveyor, belt, treadmill, SurfaceEffector2D, constant_linear_velocity, slippery, ice, friction, physics material, PhysicMaterial, moving floor, factory, escalator, wind zone, wind pushes the player -->

Ask the physics who touches the belt, and bring their speed near to its own in each tick. Slippery ground needs no code:
it is one number, `collider2.friction = 0`.

```toml
[entities.belt]
at = [6, 2.25]
shape2 = { form.rect = { size = [4, 0.5], corner = 0.25 }, fill = "#4a4f57", edge = "#e0a030", edge_width = 0.08, layer = 1 }
solid = {}
belt = { speed = 3 }
[entities.box]
prefab = "crate"
at = [4.8, 3.5]
```

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Belt {
    pub speed: f32,
}
// In `types`:
types.add::<Belt>();
// In `step`, before the physics:
let belts: Vec<_> = self.world.all::<Belt>().map(|(belt, it)| (belt, it.speed)).collect();
for (belt, speed) in belts {
    for touch in self.physics.touching(belt) {
        if let Some(body) = self.world.get_mut::<Body2>(touch.b) {
            body.velocity.x += (speed - body.velocity.x) * 0.2;
        }
    }
    self.world.each::<&mut Character2>(|_, character| {
        if character.ground == Some(belt) {
            character.walk.x += speed;
        }
    });
}
```

The box and everybody who stands on the belt go to the right with it, and fall off at its end.

```sh
agentengine run "step 50; shot; step 70; expect world/box/transform2/position/x > 7.5; set world/player/transform2/position [4.5, 3.2]; step 60; expect world/player/transform2/position/x > 6"
```
