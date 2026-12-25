# How do I keep two players in one picture, or split the screen?

<!-- world: flat -->
<!-- words: camera, two targets, multiple targets, split screen, splitscreen, CinemachineTargetGroup, target group, zoom out, both players, shared camera, viewport, SubViewport, fit -->

Let the camera follow an entity between the two and make its picture as large as they are apart. In space one word does
it: `rig.also = ["player-2"]` on a rig of the kind `top`, `side` or `orbit`.

```toml
[entities.player-2]
prefab = "crate"
at = [9, 3]
[entities.middle]
at = [6, 4]
transform2 = {}
[entities.camera.camera2]
follow = "middle"
dead_zone = [0, 0]
```

```rust
// In `step`, before the physics:
let place = |name: &str| self.world.find(name).and_then(|who| self.world.get::<Transform2>(who)).map(|it| it.position);
if let (Some(a), Some(b), Some(middle)) = (place("player"), place("player-2"), self.world.find("middle")) {
    self.world.insert(middle, Transform2::at(a.lerp(b, 0.5)));
    self.world.each::<&mut Camera2>(|_, camera| {
        let wanted = ((b.x - a.x).abs() * 0.7).max((b.y - a.y).abs() * 1.4).clamp(9., 16.);
        camera.height += (wanted - camera.height) * 0.05; // Softly.
    });
}
```

The picture grows when they part and shrinks again. There is one camera for each picture: a split screen is not possible
yet.

```sh
agentengine run "step 60; expect world/camera/camera2/height < 9.5; set world/player-2/transform2/position [26, 4]; step 120; expect world/camera/camera2/height > 14; shot"
```
