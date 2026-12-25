# How do I make a boss with phases?

<!-- world: flat -->
<!-- words: boss, phase, phases, boss fight, pattern, attack pattern, enrage, stage, health threshold, bullet hell, telegraph, second form -->

The phase comes from the health, and each phase is a list of attacks with their ticks. Announce every attack before it
comes, so that the player can learn it.

```toml
[entities.boss]
at = [14, 6.5]
shape2 = { form.circle.radius = 1.2, fill = "#8a3ffc", edge = "#3a1470", edge_width = 0.15, layer = 2 }
boss = { life = 100 }
# In `assets/prefabs/shot.toml`:
spawned = true
shape2 = { form.circle.radius = 0.2, fill = "#ff8a5c", layer = 3 }
body2 = { gravity_scale = 0 }
collider2 = { shape.ball.radius = 0.2, sensor = true }
```

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Boss {
    pub life: f32,
    #[reflect(default)]
    pub phase: u32,
    /// Ticks since the phase began.
    #[reflect(default)]
    pub time: u32,
}
// In `types`:
types.add::<Boss>();
// In `step`, before the physics:
if let Some(it) = self.world.find("boss") {
    let from = self.world.get::<Transform2>(it).map(|place| place.position).unwrap_or_default();
    let boss = self.world.get_mut::<Boss>(it).expect("the scene gives it one");
    let phase = if boss.life > 60. { 0 } else if boss.life > 25. { 1 } else { 2 };
    (boss.phase, boss.time) = if phase == boss.phase { (phase, boss.time + 1) } else { (phase, 0) };
    let time = boss.time;
    // How many shots, and every how many ticks. The first second of a phase is quiet.
    let (count, every) = [(5, 120), (9, 90), (16, 60)][phase as usize];
    if time > 60 && time % every == every - 20 {
        self.world.insert(it, Flash::new(Color::WHITE, 20)); // Watch out!
    }
    if time > 60 && time.is_multiple_of(every) {
        for i in 0..count {
            let way = Vec2::from_angle(std::f64::consts::TAU * f64::from(i) / f64::from(count)) * 5.;
            step.spawn(&mut self.world, "shot", "shot", json!({"at": from, "body2": {"velocity": way}}));
        }
        step.sound("shoot", from);
    }
}
```

It flashes, and then a ring of shots flies out, larger and more often in each phase. `set world/boss/boss/life 20` jumps
to the last one. Shots that are far away should go: `agentengine recipes shoot-bullets`.
A boss in space with attacks that are painted on the ground before they come: `agentengine recipes boss-fight`.

```sh
agentengine run "step 118; expect world/shot gone; step 20; expect world/shot-5 there; expect world/shot-6 gone; set world/boss/boss/life 20; step 1; expect world/boss/boss/phase == 2; step 140; expect world/shot-20 there; shot"
```
