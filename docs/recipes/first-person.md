# How do I see through the eyes of the player?

<!-- world: space -->
<!-- words: first person, lock the mouse, mouse lock, hide the cursor, Cursor.lockState, MOUSE_MODE_CAPTURED, first-person, FPS, FirstPersonController, FPS controller, mouse look, head bob, camera in the head, weapon view, view model, crosshair, walking simulator -->

The `rig` of kind `eyes` sits in the head, hides the figure except for its shadow, and turns at once with the mouse.
What somebody holds is a part of the camera.

```toml
# In place of the old one, all of it:
[entities.camera]
camera.fov = 70
rig = { kind = "eyes", target = "player" }
parts.lamp = { at = [0.28, -0.24, -0.6], mesh.box.size = [0.06, 0.06, 0.24], material.color = "#e0a030" }
parts.beam = { at = [0.28, -0.24, -0.75], light = { spot = 22, range = 18, energy = 6 } }
```

```rust
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    if !self.menu {
        frame.circle(frame.size * 0.5, 3., Color::WHITE);
    }
}
```

The keys of a new game walk as the camera looks. `agentengine add move/first-person` brings sprint, crouch, slide and a
hand that swings along; `system/shoot` with `weapon/arsenal` brings guns.

```sh
agentengine run "step 5; let z = world/player/transform/position/z; hold w; step 60; release w; shot; expect world/player/transform/position/z < 3; send look yaw=90; step 2; hold w; step 40; expect world/player/transform/position/x < -1"
```
