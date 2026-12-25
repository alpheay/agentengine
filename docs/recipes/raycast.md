# How do I cast a ray and see what it hits?

<!-- world: flat -->
<!-- words: raycast, ray cast, Physics.Raycast, Physics2D.Raycast, RayCast2D, RayCast3D, intersect_ray, LineTraceByChannel, line trace, sphere cast, shape cast, overlap, laser, line of sight, ground check, hit test, layer mask -->

`self.physics.ray(from, direction, length, &filter)` returns the nearest hit with its entity, point, normal and
distance. The filter leaves somebody out or asks only for some layers.

```rust
// At the top of `src/state.rs`:
use agentengine_game::physics::Filter2;
// In `struct State`:
/// Where the laser ends.
pub laser: Option<[Vec2; 2]>,
// In `Ok(Self { .. })` of `new`:
laser: None,
// In `step`, after the physics:
self.laser = self.world.find("player").and_then(|player| {
    let from = self.world.get::<Transform2>(player)?.position;
    let filter = Filter2::all().without(player); // Or `Filter2::on("enemy")`: `collider2.layers = ["enemy"]`.
    let hit = self.physics.ray(from, Vec2::new(1., 0.25), 30., &filter)?;
    step.log(json!({"sees": self.world.label(hit.entity), "at": hit.distance}));
    Some([from, hit.point])
});
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    if let Some([from, to]) = self.laser {
        frame.over().line(from, to, 0.06, Color::hex(0xe8574aff));
        frame.over().circle(to, 0.15, Color::WHITE);
    }
}
```

The red line ends at the first tile in its way. `cast` moves a whole shape instead of a point, `overlap` lists what is
inside of one, and `wall(from, to)` asks whether somebody can be seen. `shot --overlay physics` shows all colliders. In
space the filter is `physics::Filter`, and `input.hit(&self.physics)` is what lies below the pointer.

```sh
agentengine run "step 30; expect laser/0/x == 3.5 --within 0.2; expect laser/1/x > 8; shot"
```
