# How do spikes or an enemy hurt the player, who then blinks for a moment?

<!-- world: flat -->
<!-- words: health, hurt, damage, take damage, TakeDamage, ApplyDamage, hit points, HP, lives, invincibility, invincibility frames, i-frames, mercy, blink, knockback, hazard, trap, spikes, lava, enemy contact, die, death, kill player -->

First `agentengine add system/health`. `health` counts and forgives: after a blow nothing else hurts for `mercy` ticks.
What the blow looks like is up to the game: it throws the player back, stops the world for a moment and lets him blink.

```toml
[entities.player]
health = { most = 3, mercy = 70 }

[entities.spikes]
at = [[8.5, 2.25], [9.5, 2.25]]
shape2 = { form.polygon = [[-0.5, -0.25], [-0.25, 0.4], [0, -0.25], [0.25, 0.4], [0.5, -0.25]], fill = "#8d99ae", layer = 1 }
sharp = {}
```

```rust
// At the top of `src/state.rs`:
use crate::kit::health::{self, Blow, Health};
// At the end of `src/state.rs`:
/// Hurts whoever touches it.
#[derive(Clone, Reflect, Component)]
pub struct Sharp {}
// In `types`:
types.add::<Sharp>();
// In `step`, after the physics:
health::step(&mut self.world);
if let Some(player) = self.world.find("player") {
    let place = |who: Entity| self.world.get::<Transform2>(who).map_or(Vec2::ZERO, |place| place.position);
    let at = place(player);
    let near = self.world.all::<Sharp>().map(|(it, _)| (it, at - place(it))).find(|(_, way)| way.length() < 0.95);
    if let Some((it, way)) = near
        && health::hurt(&mut self.world, Blow { to: Some(player), by: Some(it), harm: 1., ..Blow::default() }).is_hurt()
    {
        let character = self.world.get_mut::<Character2>(player).expect("it walks");
        character.velocity = vec2(way.x().signum() * 9., 11.);
        step.sound("hurt", at);
        step.freeze(&mut self.world, 4);
        step.shake(&mut self.world, 0.4, at);
    }
    let health = self.world.get::<Health>(player).expect("the scene gives it");
    let (dead, blinks) = (health.is_down(), health.safe / 5 % 2 == 1);
    self.world.get_mut::<Shape2>(player).expect("the scene gives it").visible = !blinks;
    if dead && let Ok(new) = Self::new(&mut step.start(0, None)) {
        *self = new;
    }
}
```

`feel/hit` and `feel/numbers` show blows with one line each.

```sh
agentengine run "hold d; until world/player/health/lost > 0 --max 200; release d; step 6; shot; expect world/player/health/lost == 1; step 20; expect world/player/transform2/position/x < 8.4"
```
