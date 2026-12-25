# How do I let something turn and float up and down, all the time?

<!-- world: space -->
<!-- words: rotate, rotation, spin, spinning, turn, hover, bob, float, continuously, forever, loop, idle, Transform.Rotate, rotate_y, AddActorLocalRotation, RotatingMovement, sine, sin, wave, up and down -->

Compute it from the tick that it is, not from what it was a tick ago: then it never drifts, and a saved game goes on at
the same place. `real::sin` is a sine that is the same on every computer.

```toml
[entities.gem]
at = [[1.2, 1, 3], [2.2, 1, 3], [3.2, 1, 3]]
hovers = { height = 0.15, seconds = 2, turn = 90 }
mesh.rounded_box = { size = [0.45, 0.45, 0.45], radius = 0.06 }
material = { color = "#4fc3e8", emission = "#1a6f8f" }
```

```rust
// At the top of `src/state.rs`:
use agentengine_game::math::real;
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Hovers {
    /// So far it goes up and down, in metres.
    pub height: f64,
    /// How long that takes.
    pub seconds: f64,
    /// Degrees in each second.
    pub turn: f64,
    /// Where it was put.
    #[reflect(default)]
    pub from: Option<Vec3>,
}
// In `types`:
types.add::<Hovers>();
// In `step`, before the physics:
let seconds = step.tick.0 as f64 * step.seconds;
self.world.each::<(&mut Transform, &mut Hovers)>(|_, (place, hovers)| {
    let from = *hovers.from.get_or_insert(place.position);
    // Not all at once: whoever is further to the right is a little later.
    let at = std::f64::consts::TAU * (seconds / hovers.seconds + from.x as f64 * 0.2);
    place.position = from + Vec3::UP * (real::sin(at) * hovers.height);
    place.rotation = Quat::from_axis_angle(Vec3::UP, (seconds * hovers.turn).to_radians());
});
```

Three stones turn in the air, one after the other like a wave. For something that turns by a push `body.spin` is enough,
and `pickup` of `system/pickup` does this for everything that lies around.

```sh
agentengine run 'step 20; let y = world/gem-1/transform/position/y; expect world/gem-2/transform/position/y != $y; shot; step 120; expect world/gem-1/transform/position/y == $y --within 0.02'
```
