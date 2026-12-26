# How do I make it rain or snow?

<!-- world: space -->
<!-- words: rain, snow, weather, storm, thunder, lightning, fog, mist, wind, particle system, ParticleSystem, GPUParticles3D, Niagara, wet, winter -->

Rain is an emitter on the ground below the camera, whose drops fall from 12 metres above it, with a sound that is heard
everywhere and a sky without sun. All three stand in the scene; the code carries the emitter along and lets it thunder.

```toml
# In place of the old one, all of it:
[entities.sky]
sky = { mood = "overcast", sun_energy = 0.3, fog = 60, color = "#8f9aa5", ambient = 0.9 }
sound = { file = "rain", volume = 0.6 }

[entities.rain]
at = [0, 0, 0]
emitter.effect = "rain"      # Or "snow", with the sound "wind".

[entities.wind]
wind = { strength = 1.2, gusts = 0.8 }
```

```rust
// In `struct State`:
pub random: Random,
/// Ticks until the next thunder.
pub thunder: u32,
// In `Ok(Self { .. })` of `new`:
random: start.random.clone(),
thunder: 200,
// In `step`, before the physics:
let eye = Eye::of(&self.world).map_or(Vec3::ZERO, |eye| eye.place.origin);
if let Some(rain) = self.world.find("rain").and_then(|rain| self.world.get_mut::<Transform>(rain)) {
    rain.position = vec3(eye.x(), 0., eye.z());
}
self.thunder -= 1;
let flash = f64::from(self.thunder.saturating_sub(1) < 4);
if let Some(sky) = self.world.find("sky").and_then(|sky| self.world.get_mut::<Sky>(sky)) {
    sky.ambient = (0.9 + flash * 2.5) as f32;
}
if self.thunder == 0 {
    self.thunder = self.random.whole(400, 1200) as u32;
    step.sound("explosion", ()).pitch = 0.4;
    step.shake(&mut self.world, 0.15, ());
}
```

Mist that lamps and the sun shine through is `sky.air`, see the recipe `beams-of-light`.
`agentengine add light/overcast` has a better sky, and `sound/ambience` real rain, thunder and rooms that keep it out.

```sh
agentengine run "step 150; shot; until thunder > 300 --max 400; expect world/rain/transform/position/z > 5"
```
