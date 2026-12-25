# How do I add a dash with after-images?

<!-- world: flat -->
<!-- words: dash, dodge, afterimage, ghost, trail, speed, burst, sprint, evade, i-frames, blink -->

For a few ticks the game sets the velocity itself, and then the player walks on. An after-image is an entity of its own
with the shape of the player, that fades and goes away.

```rust
// At the end of `src/state.rs`:
/// Fades, and is gone after so many ticks.
#[derive(Clone, Reflect, Component)]
pub struct Ghost {
    pub left: u32,
}
// In `types`:
types.add::<Ghost>();
// In `struct State`:
/// Ticks of the dash that are left, and below 0 until the next one.
pub dash: i32,
pub side: f32,
// In `Ok(Self { .. })` of `new`:
dash: 0, side: 1.,
// In `enum Command`:
Dash,
// In `settings`:
settings.bindings.action("dash", ["shift", "pad west"]);
// In `controls`:
if input.pressed("dash") {
    send.push(Command::Dash);
}
// In `step`, with the other commands:
Command::Dash if self.dash == 0 => {
    self.dash = 10;
    step.sound("whoosh", ());
}
Command::Dash => {}
// In `step`, before the physics:
self.side = if walk == 0. { self.side } else { walk.signum() };
self.dash = if self.dash == 1 { -30 } else { self.dash - self.dash.signum() };
if let Some(player) = self.world.find("player").filter(|_| self.dash > 0) {
    let character = self.world.get_mut::<Character2>(player).expect("it walks");
    (character.walk, character.velocity) = (Vec2::new(self.side * 22., 0.), Vec2::new(self.side * 22., 0.));
    let look = self.world.get::<Transform2>(player).cloned().zip(self.world.get::<Shape2>(player).cloned());
    if let Some((place, mut shape)) = look.filter(|_| self.dash % 3 == 0) {
        shape.layer -= 1;
        let image = self.world.spawn_unnamed();
        self.world.with(image, place).with(image, shape).with(image, Ghost { left: 18 });
    }
}
let mut gone = Vec::new();
self.world.each::<(&mut Shape2, &mut Ghost)>(|who, (shape, ghost)| {
    shape.fill = shape.fill.with_alpha(f64::from(ghost.left) / 24.);
    ghost.left = ghost.left.saturating_sub(1);
    gone.extend((ghost.left == 0).then_some(who));
});
for who in gone {
    self.world.despawn(who);
}
```

Shift shoots the player ahead, also in the air, with four fading shapes behind. `move/platformer`, `move/flat-top-down`
and `move/legs` have a finished dash.

```sh
agentengine run "step 20; let x = world/player/transform2/position/x; press shift; step 10; shot; expect world/*/ghost there; expect world/player/transform2/position/x > 6; step 40; expect dash == 0; expect world/*/ghost gone"
```
