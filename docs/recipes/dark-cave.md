# How do I make a dark level with a torch?

<!-- world: flat -->
<!-- words: light, lights, 2D light, Light2D, PointLight2D, CanvasModulate, URP, lamp, torch, flashlight, darkness, dark, cave, shadow, shadows, LightOccluder2D, night, glow, flicker, lighting -->

As soon as a flat scene has a lamp, everything is only as bright as its light. `ambient2` says how dark the rest is, and
the tiles of a level throw shadows by themselves.

```toml
[entities.dark]
ambient2 = { color = "#8fa4ff", energy = 0.1 }

[entities.player.parts.torch]
at = [0, 0.3]
light2 = { color = "#ffc27a", energy = 1.4, radius = 6.5 }

[entities.lamp]
at = [[11.5, 4.6], [16.5, 7.6], [22.5, 9.6]]
shape2 = { form.circle.radius = 0.14, fill = "#ffe9a8", layer = 3, lighting = "unlit" }
light2 = { color = "#ffd98a", energy = 1.2, radius = 4.5, falloff = 2.5 }
```

```rust
// In `step`, before the physics:
// It flickers: two waves that never fit together, and no chance.
let wave = agentengine_game::math::real::sin(step.time * 11.) + agentengine_game::math::real::sin(step.time * 17.3);
if let Some(light) = self.world.find("player.torch").and_then(|it| self.world.get_mut::<Light2>(it)) {
    light.energy = (1.4 + wave * 0.08) as f32;
}
```

A lamp for a direction has an `angle` of 60, and `degrees = 90` beside its `at` turns it upwards. In space it is
`light = { range = 9 }` on an entity, with `spot` for a direction, and `sky.mood = "night"` or the piece `light/dungeon`
for the dark. There its light can be seen in the air too, see the recipe `beams-of-light`.

```sh
agentengine run 'step 20; let e = world/player.torch/light2/energy; step 5; expect world/player.torch/light2/energy != $e; hold d; step 70; shot'
```
