# How do I pick something up, carry it and throw it?

<!-- world: space -->
<!-- words: pick up, pickup, grab, carry, hold, throw, drop, attach, SetParent, reparent, FixedJoint, PinJoint3D, physics handle, PhysicsHandle, gravity gun, interact, crate, Portal, Half-Life -->

The thing stays a body of the physics: in every tick it gets the velocity that brings it before the chest. So it pushes
others, bumps into walls and swings a little, and letting go is nothing but to stop that.

```rust
// In `struct State`:
pub held: Option<Entity>,
// In `Ok(Self { .. })` of `new`:
held: None,
// In `enum Command`:
/// Take what is near, or let it go: thrown ahead with `true`.
Hand(bool),
// In `settings`:
settings.bindings.action("hand", ["g", "pad west"]).action("throw", ["mouse left", "pad right trigger"]);
// In `controls`:
if input.pressed("hand") || self.held.is_some() && input.pressed("throw") {
    send.push(Command::Hand(input.pressed("throw")));
}
// In `step`, with the other commands:
Command::Hand(throw) => hand = Some(*throw),
// In place of `let (mut walk, mut jump) = (Vec2::ZERO, false);`:
let (mut walk, mut jump, mut hand) = (Vec2::ZERO, false, None);
// In `step`, before the physics:
if let Some(place) = self.world.find("player").and_then(|player| self.world.get::<Transform>(player)).copied() {
    let hands = place.position + Vec3::UP * 1.2 + place.forward() * 1.1;
    let near = |it: Entity| self.world.global(it).origin.distance_to(hands);
    match (hand, self.held) {
        (Some(_), None) => {
            let bodies = self.world.all::<Body>().map(|(it, _)| it).filter(|it| near(*it) < 1.4);
            self.held = bodies.min_by(|a, b| near(*a).total_cmp(&near(*b)));
        }
        (Some(throw), Some(it)) => {
            let body = self.world.get_mut::<Body>(it).expect("only bodies are held");
            body.velocity = if throw { place.forward() * 9. + Vec3::UP * 3. } else { Vec3::ZERO };
            self.held = None;
        }
        (None, Some(it)) => {
            let way = hands - self.world.global(it).origin;
            // Something stands in between: it slips out of the hands.
            self.held = self.held.filter(|_| way.length() < 2.);
            if let Some(body) = self.world.get_mut::<Body>(it) {
                (body.velocity, body.spin) = (way * 12., Vec3::ZERO);
            }
        }
        (None, None) => {}
    }
}
```

G takes the nearest crate and puts it down, the left button throws it. A sword in the hand of a figure is no body but a
part with `attached = { bone = "handslot.r" }`.

```sh
agentengine run "set world/player/transform/position [-0.95, 0, -5.4]; step 5; press g; hold a; step 50; release a; shot; expect held != null; expect world/crate-*/transform/position/y > 0.4; hold w; step 5; press 'mouse left'; step 2; expect held == null; step 20; expect world/player/character/on_ground"
```
