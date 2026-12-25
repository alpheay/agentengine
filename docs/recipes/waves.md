# How do enemies come in waves, one harder than the other?

<!-- world: flat -->
<!-- words: wave, waves, spawner, enemy spawner, wave spawner, spawn enemies, horde, survival, tower defense, rounds, next wave, difficulty, arena, spawn point, respawn enemies, spawn faster over time, more enemies over time, harder over time -->

A table says what comes in each wave. The state knows the wave, how many are still to come and when the next one is due;
the wave is over when all have come and nobody is left.

```toml
# In `assets/prefabs/slime.toml`:
spawned = true                              # The code makes them, and no scene.
shape2 = { form.rect = { size = [0.8, 0.6], corner = 0.28 }, fill = "#6fcf5f", layer = 2 }
character2 = {}
solid = {}
foe = { speed = 2 }
```

```rust
// At the end of `src/state.rs`:
/// Walks towards the player.
#[derive(Clone, Reflect, Component)]
pub struct Foe {
    pub speed: f64,
}
/// How many, how many ticks between two of them, and how fast they are.
const WAVES: &[(u32, u32, f64)] = &[(2, 50, 2.), (4, 35, 2.5), (6, 20, 3.2)];
// In `types`:
types.add::<Foe>();
// In `struct State`:
pub wave: usize,
pub to_come: u32,
/// Ticks until the next one.
pub pause: u32,
// In `Ok(Self { .. })` of `new`:
wave: 0, to_come: WAVES[0].0, pause: 60,
// In `step`, before the physics:
let (_, every, speed) = WAVES[self.wave % WAVES.len()];
self.pause = self.pause.saturating_sub(1);
if self.to_come > 0 && self.pause == 0 {
    let side = if self.to_come.is_multiple_of(2) { 1.5 } else { 13.5 };
    let foe = json!({"at": [side, 5], "foe": {"speed": speed}});
    step.spawn(&mut self.world, "slime", "slime", foe);
    (self.to_come, self.pause) = (self.to_come - 1, every);
} else if self.to_come == 0 && self.world.first::<Foe>().is_none() {
    self.wave += 1;
    (self.to_come, self.pause) = (WAVES[self.wave % WAVES.len()].0, 120);
    step.sound("power", ());
}
let player = self.world.find("player").and_then(|player| self.world.get::<Transform2>(player));
if let Some(at) = player.map(|place| place.position) {
    self.world.each::<(&Foe, &Transform2, &mut Character2)>(|_, (foe, place, character)| {
        character.walk = vec2((at.x() - place.position.x()).signum() * foe.speed, 0.);
    });
}
// In `ui`:
ui.anchor(Anchor::Top).id("wave").panel(|ui| ui.heading(format!("Wave {}", self.wave + 1)));
```

After the last one it begins again with the first. A boss is one more line with its own prefab. In a file, with
pauses, so many at once, special rounds and without an end: `agentengine add system/waves`, for any prefab.

```sh
agentengine run "until world/slime* there --max 200; until to_come == 0 --max 400; step 60; shot; expect wave == 0; set world/slime null; set world/slime-2 null; step 2; expect wave == 1; until world/slime* there --max 200; expect to_come < 4"
```
