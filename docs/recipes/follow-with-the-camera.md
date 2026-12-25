# How does the camera follow the player?

<!-- world: flat -->
<!-- words: camera, camera follow, follow player, Cinemachine, CinemachineVirtualCamera, Camera2D, Camera3D, SpringArm3D, SpringArm, orthographic, zoom, zoom with the mouse wheel, scroll, dead zone, look ahead, smoothing, damping, limits, camera bounds, confiner, room camera, third person camera, orbit, orbit camera, rotate the camera around, camera around an object, camera goes through walls, camera collision -->

It is written in the scene: `follow` with a field in which nothing moves, a little delay, and the limits of the level.
In the step the game only changes numbers of it, such as looking ahead or showing more in a boss fight.

```toml
[entities.camera]
camera2 = { height = 10, follow = "player", dead_zone = [2, 3], smoothing = 0.1, limits = { position = [0, 0], size = [43, 16] } }
```

```rust
// In `step`, before the physics:
let boss = self.world.find("player").and_then(|player| self.world.get::<Transform2>(player));
let boss = boss.is_some_and(|place| place.position.x > 20.);
self.world.each::<&mut Camera2>(|_, camera| {
    // Look ahead, softly, and see more behind the bridge.
    camera.offset.x += (walk * 2. - camera.offset.x) * 0.04;
    camera.height += (if boss { 14. } else { 10. } - camera.height) * 0.05;
});
```

In space it is `rig = { kind = "behind", target = "player" }`, which also stays out of walls; the other kinds are
`eyes`, `top`, `side`, `orbit`, `free` and `still`, and the mouse wheel zooms `top` and `orbit`.
`agentengine motion "hold d; step 90"` finds a camera that trembles.

```sh
agentengine run "step 5; hold d; step 60; expect world/camera/camera2/offset/x > 1; release d; set world/player/transform2/position [24, 4]; step 120; shot; expect world/camera/camera2/height > 13"
```
