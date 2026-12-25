# How do I let a text rise and fade, such as +10?

<!-- world: flat -->
<!-- words: floating text, popup, pop-up, damage numbers, score popup, +10, combat text, fade, rise, TextMeshPro, Label, toast, message, notification -->

`text2` is a text in the world. A small component lets it rise and takes it away again.

```rust
// At the end of `src/state.rs`:
/// Goes up, fades, and is gone after a second.
#[derive(Clone, Default, Reflect, Component)]
pub struct Rises {
    pub ticks: u32,
}
// In `types`:
types.add::<Rises>();
// In `step`, after the physics:
let mut over = Vec::new();
self.world.each::<(&mut Transform2, &mut Text2, &mut Rises)>(|who, (place, text, rises)| {
    rises.ticks += 1;
    let t = f64::from(rises.ticks) / 60.;
    place.position += Vec2::new(0., 2.5) * ((1. - t) * step.seconds); // Fast at first, then slower.
    text.color = text.color.with_alpha((2. - 2. * t).min(1.));
    over.extend((rises.ticks >= 60).then_some(who));
});
for who in over {
    self.world.despawn(who);
}
// In place of `step.effect(&mut self.world, "sparks", at);`:
step.effect(&mut self.world, "sparks", at);
let text = self.world.spawn_unnamed();
self.world.with(text, Transform2::at(at + Vec2::new(0., 0.5))).with(text, Rises::default());
let look = Text2 { outline: Color::BLACK, outline_width: 0.08, layer: 5, ..Text2::new("+10", 0.6) };
self.world.insert(text, look);
```

A coin that is taken leaves `+10` above it for a second. For harm in a fight there is `feel/numbers`, and for a message
at the edge of the screen `ui.toast("Saved")`.

```sh
agentengine run "hold d; until taken == 1 --max 120; step 12; expect world/*/text2/text == +10; shot; release d; step 60; expect world/*/rises gone"
```
