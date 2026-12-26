# How do I draw lines and texts to find a mistake?

<!-- world: space -->
<!-- words: debug, debugging, Gizmos, OnDrawGizmos, Debug.DrawLine, Debug.DrawRay, Debug.Log, print, DrawDebugLine, DrawDebugSphere, print string, log, console, visualise, collision shapes, wireframe, overlay, inspector -->

`step.line` and `step.label` draw into the world for one tick and are no part of the state. `step.log` tells it as data.
Most mistakes need none of them: overlays of the engine show colliders, paths and names.

```rust
// In `step`, after the physics:
if let Some((friend, walker)) = self.world.first::<Walker>() {
    let at = self.world.global(friend).origin;
    let mut from = at + Vec3::UP * 0.1;
    for next in walker.path() {
        step.line(from, next + Vec3::UP * 0.1, Color::hex(0xffd257ff));
        from = next + Vec3::UP * 0.1;
    }
    let speed = self.world.get::<Character>(friend).map_or(0., |character| character.velocity.length());
    step.label(at + Vec3::UP * 2., format!("{speed:.1} m/s"), Color::WHITE);
    if step.tick.0.is_multiple_of(60) {
        step.log(json!({"speed": speed, "arrived": walker.has_arrived()}));
    }
}
```

From outside, without any code: `agentengine shot --overlay physics,nav,names`,
`agentengine step 60 --watch world/friend/transform/position,taken` for a table of values,
`agentengine log --since 100`, and `agentengine try "..."` for what a script changes. What only you should see:
`if frame.overlay("paths") { .. }` in `draw`, and `shot --overlay paths`. Is it the surfaces or the light that look wrong,
ask `why-it-looks-wrong`.

```sh
agentengine run "step 40; shot; expect world/friend/walker/state == moving; log"
```
