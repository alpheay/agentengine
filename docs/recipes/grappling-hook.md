# How do I make a grappling hook or a rope to swing on?

<!-- world: flat -->
<!-- words: grappling hook, grapple, hook, rope, swing, tether, DistanceJoint2D, SpringJoint, PinJoint2D, web, pull, chain, joint, zip -->

Aim a ray, keep where it has hit and how long the rope is, and let nobody get farther away than that: whoever is at the
end of the rope loses the part of the velocity that points outwards. Gravity does the swinging.

```rust
// At the top of `src/state.rs`:
use agentengine_game::physics::Filter2;
// In `struct State`:
/// Where the hook holds, and the length of the rope.
pub hook: Option<(Vec2, f64)>,
// In `Ok(Self { .. })` of `new`:
hook: None,
// In `enum Command`:
Hook(Vec2),
LetGo,
// In `settings`:
settings.bindings.action("hook", ["mouse left"]);
// In `controls`:
if input.pressed("hook") {
    send.push(Command::Hook(input.pointer2()));
}
if input.released("hook") {
    send.push(Command::LetGo);
}
// In `step`, with the other commands:
Command::Hook(at) => {
    self.hook = self.world.find("player").and_then(|player| {
        let from = self.world.get::<Transform2>(player)?.position;
        let hit = self.physics.ray(from, *at - from, 12., &Filter2::all().without(player))?;
        self.world.get_mut::<Character2>(player)?.jump = 6.; // Off the ground, or it only pulls him along.
        Some((hit.point, from.distance_to(hit.point)))
    });
}
Command::LetGo => self.hook = None,
// In `step`, before the physics:
if let (Some((at, length)), Some(player)) = (&mut self.hook, self.world.find("player")) {
    *length = (*length - 3. * step.seconds).max(1.5); // It pulls him up a little.
    let place = self.world.get::<Transform2>(player).map(|place| place.position).unwrap_or_default();
    let character = self.world.get_mut::<Character2>(player).expect("the player has one");
    let (away, far) = (at.direction_to(place), at.distance_to(place));
    if far > *length {
        let outwards = character.velocity.dot(away) + (far - *length) * 8.;
        character.velocity += away * -outwards.max(0.);
    }
    character.gravity = Some(25.);
    character.walk = character.velocity; // Without a wish of his own he would brake in the air.
}
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    if let (Some((at, _)), Some(player)) = (&self.hook, self.world.find("player")) {
        let from = frame.place2(player).position;
        frame.over().line(from, *at, 0.06, Color::hex(0x5b3a21ff));
        frame.over().circle(*at, 0.12, Color::WHITE);
    }
}
```

Hold the left button on a platform and the player swings below it. For things that hang by themselves a `joint2` with
`kind.rope.length` is enough: `agentengine describe joint2`.

```sh
agentengine run "set world/player/transform2/position [13.8, 3]; step 10; send hook {x:16.5,y:6}; step 20; shot; expect hook there; expect world/player/character2/on_ground == false; step 30; expect world/player/transform2/position/y > 2.6; send let_go; step 1; expect hook == null"
```
