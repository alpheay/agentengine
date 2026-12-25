# How do I shake the camera and make a hit felt?

<!-- world: flat -->
<!-- words: shake, screen shake, camera shake, juice, impact, Cinemachine impulse, trauma, punch, freeze, rumble, vibration, flash, hit stop, game feel, feedback -->

One line each: the camera shakes and settles by itself, the world stops for a moment, the gamepad rumbles, and `Flash`
colours whoever was hit. A place makes what is far away shake less.

```rust
// In `step`, after the physics:
// Nothing new happens while the world stands still, and the same blow must not count twice.
let touches = if step.is_frozen(&self.world) { Vec::new() } else { self.physics.contacts() };
for touch in touches.iter().filter(|touch| touch.impulse > 8.) {
    step.shake(&mut self.world, 0.5, touch.point); // 0.2 is a step, 1 an explosion.
    step.freeze(&mut self.world, 3);
    step.rumble(0.6, 0.2);
    step.effect(&mut self.world, "dust", touch.point);
    self.world.insert(touch.a, Flash::new(Color::WHITE, 6));
}
```

```toml
[entities.heavy]
prefab = "crate"
at = [8, 14]
body2.mass = 5
```

The heavy crate lands, the picture shakes for half a second, and dust flies. `feel/hit` does all this for fights, small
for a scratch and large for the last blow.

```sh
agentengine run "until world/camera/camera2/trauma > 0.1 --max 200; step 4; shot; step 90; expect world/camera/camera2/trauma < 0.05"
```
