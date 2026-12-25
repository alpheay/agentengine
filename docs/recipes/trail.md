# How do I draw a trail behind something that moves?

<!-- world: space -->
<!-- words: trail, TrailRenderer, Trail2D, Line2D, ribbon, streak, tail, comet, line behind, moving object, motion trail, sword trail, slash, swoosh, light trail, contrail, tire marks -->

A `trail` beside the mesh keeps where its edge has been, and draws a soft band there that gets narrower. With `from` and
`to` at the same place it is a line, with two places it is as wide as a blade.

```toml
[entities.comet]
at = [2.6, 0.5, 2.5]                        # Around this place it flies.
circles = { radius = 2, seconds = 1.6 }
mesh.ball.radius = 0.12
material = { color = "#ffd27a", emission = "#ff9a2e" }
trail = { from = [0, 0, 0], to = [0, 0, 0], width = 0.22, speed = 0, seconds = 0.9, color = "#ff8a1f" }
[entities.blade]
at = [2.6, 1.6, 2.5]
circles = { radius = 1.4, seconds = -1.2 }
mesh.box.size = [0.06, 0.7, 0.06]
material = { color = "#cfe6ff", metallic = 1, roughness = 0.3 }
trail = { from = [0, -0.35, 0], to = [0, 0.35, 0], speed = 0, seconds = 0.35, color = "#bfe0ff" }
```

```rust
// At the top of `src/state.rs`:
use agentengine_game::math::real;
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Circles {
    pub radius: f64,
    /// For once around. Less than 0 goes the other way.
    pub seconds: f64,
    #[reflect(default)]
    pub around: Option<Vec3>,
}
// In `types`:
types.add::<Circles>();
// In `step`, before the physics:
let seconds = step.tick.0 as f64 * step.seconds;
self.world.each::<(&mut Transform, &mut Circles)>(|_, (place, circles)| {
    let around = *circles.around.get_or_insert(place.position);
    let at = std::f64::consts::TAU * seconds / circles.seconds;
    place.position = around + (Vec3::RIGHT * real::cos(at) + Vec3::FORWARD * real::sin(at)) * circles.radius;
});
```

Without `speed = 0` it is only seen while the edge is fast, as with the blades of `agentengine add weapon/blades`.
`glow = true` is for magic at night. In a flat game a trail is made of shapes that fade: `agentengine recipes dash`.

```sh
agentengine run 'step 58; let x = world/comet/transform/position/x; step 96; expect world/comet/transform/position/x == $x --within 0.01; step 48; expect world/comet/transform/position/x != $x; shot'
```
