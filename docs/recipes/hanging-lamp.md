# How do I hang something on a chain, or join two things?

<!-- world: flat -->
<!-- words: joint, joints, hinge, HingeJoint, HingeJoint2D, PinJoint2D, rope, chain, swing, pendulum, lamp, bridge, spring, SpringJoint, DampedSpringJoint2D, wrecking ball, ragdoll, door hinge, FixedJoint, weld -->

A `joint2` on one entity holds it to another, or to the air. Its kinds are `hinge`, `rope`, `spring`, `slider` and
`fixed`, and with a `strength` it breaks when it is pulled too hard.

```toml
[entities.lamp]
at = [6, 7]
shape2 = { form.circle.radius = 0.5, fill = "#ffd257", edge = "#8a5a2e", edge_width = 0.12, layer = 2 }
solid = {}
body2 = { velocity = [6, 0], mass = 3 }
joint2 = { kind.rope.length = 4, to_anchor = [6, 10.5] }   # Without `to` it hangs in the air.
[entities.link]                             # link-1 to link-6, from the top down.
at = { line = 6, from = [18, 11.7], step = [0, -0.6] }
shape2 = { form.rect = { size = [0.25, 0.65], corner = 0.1 }, fill = "#6d7480", layer = 1 }
solid = {}
body2 = { mass = 1, damping = 0.2 }
```

```rust
// At the top of `src/state.rs`:
use agentengine_game::physics::{Joint2, JointKind2};
// In place of `let world = start.load("main")?;`:
let mut world = start.load("main")?;
let mut above = None; // The first link holds to the air.
for i in 1..=6 {
    let link = world.find(&format!("link-{i}"));
    let Some(link) = link else { break };
    let kind = JointKind2::Hinge { limits: None, motor: None };
    world.insert(link, Joint2 { to: above, kind, anchor: Vec2::new(0., 0.3), ..Joint2::default() });
    above = Some(link);
}
if let Some(body) = above.and_then(|last| world.get_mut::<Body2>(last)) {
    body.velocity = Vec2::new(6., 0.);
}
```

The lamp swings on its rope, and the chain bends in every link. In space it is a `joint`, and `level/doors` has finished
doors.

```sh
agentengine run "step 20; expect world/lamp/transform2/position/x > 6.5; expect world/link-6/transform2/position/x > 18.5; shot; step 200; expect world/link-6/transform2/position/y > 8"
```
