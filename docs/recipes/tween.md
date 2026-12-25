# How do I move something smoothly from here to there?

<!-- world: flat -->
<!-- words: tween, ease, easing, interpolate, lerp, animate, slide, smooth, DOTween, Tween, create_tween, iTween, transition, move over time, AnimationCurve -->

A small component of your own holds the way and the time, and `step` computes the place from it. With a curve at both
ends it starts and stops softly.

```toml
[entities.sign]
at = [8, 8]
shape2 = { form.rect = { size = [3, 1.2], corner = 0.2 }, fill = "#7a5cd6", layer = 2 }
slide = { from = [8, 8], to = [8, 4.5], seconds = 1.5 }
```

```rust
// At the end of `src/state.rs`:
/// Goes from one place to another, and is gone when it is there.
#[derive(Clone, Reflect, Component)]
pub struct Slide {
    pub from: Vec2,
    pub to: Vec2,
    pub seconds: f64,
    #[reflect(default)]
    pub time: f64,
}
// In `types`:
types.add::<Slide>();
// In `step`, before the physics:
let mut there = Vec::new();
self.world.each::<(&mut Transform2, &mut Slide)>(|who, (place, slide)| {
    slide.time += step.seconds;
    let t = (slide.time / slide.seconds).min(1.);
    let soft = t * t * (3. - 2. * t); // Or 1 - (1 - t)^3 to start at once, or t itself for an even speed.
    place.position = slide.from.lerp(slide.to, soft);
    if t == 1. {
        there.push(who);
    }
});
for who in there {
    self.world.remove::<Slide>(who);
}
```

The sign glides down and stops. The same works for a colour, a size or the volume of a sound.

```sh
agentengine run "step 45; expect world/sign/transform2/position/y == 6.25 --within 0.2; step 60; expect world/sign/transform2/position/y == 4.5; expect world/sign/slide gone; shot"
```
