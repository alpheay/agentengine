# How does the music follow the danger?

<!-- world: space -->
<!-- words: music, dynamic music, adaptive music, combat music, AudioMixer snapshot, FMOD, Wwise, crossfade, layers, intensity, battle music, background music, AudioSource, AudioStreamPlayer, soundtrack -->

First `agentengine add music/fight`. A piece has layers for a `heat` from 0 to 1. The game says how hot it is, and the
layers come and go at the next bar.

```toml
[entities.foe]
at = [-6, 0, -20]
character = {}
animator = { model = "mannequin", graph = "person" }
material.color = "#c9543f"
foe = {}
```

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Foe {}
// In `types`:
types.add::<Foe>();
// In `struct State`:
/// From 0, calm, to 1.
pub danger: f64,
// In `Ok(Self { .. })` of `new`:
danger: 0.,
// In `step`, before the physics:
if let Some(player) = self.world.find("player") {
    let at = self.world.global(player).origin;
    let near = |foe: Entity| (1.2 - self.world.global(foe).origin.distance_to(at) / 20.).clamp(0., 1.);
    let wanted = self.world.all::<Foe>().map(|(foe, _)| near(foe)).fold(0., f64::max);
    // It gets hot at once, and calms down slowly.
    self.danger += (wanted - self.danger) * if wanted > self.danger { 0.05 } else { 0.004 };
}
step.music("fight");
step.heat(self.danger as f32);
```

`step.stinger("found")` is a short figure on the next beat. One file is enough too: `music = "theme.ogg"` beside the
sky.

```sh
agentengine run "step 60; expect danger < 0.1; set world/player/transform/position [-6, 0, -14]; step 120; expect danger > 0.8; shot; set world/player/transform/position [0, 0, 30]; step 300; expect danger < 0.5; expect danger > 0.1"
```
