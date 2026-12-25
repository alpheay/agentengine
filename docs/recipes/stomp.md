# How do I put enemies into a platformer that I can jump on?

<!-- world: flat -->
<!-- words: enemy, enemies, goomba, koopa, slime, snail, stomp, jump on enemies, jump on head, platformer enemy, patrol, turn at the edge, 2d enemy, Mario, bee, spiky -->

First `agentengine add system/enemy-flat foe/flat-platformer`. There are eleven of them: slime, ladybug, mouse, frog,
bee, wasp, snail with a shell to kick, cannon, a block that falls, and two that hurt whoever jumps on them.

```toml
[entities.player]
collider2.layers = "hero"                   # The foes hurt it, and do not stop it.
health = { most = 100, mercy = 60, team = "us" }
[entities.slime]
prefab = "foes-flat/slime"
at = [[7, 2], [28, 2]]                      # The ground between its feet.
[entities.snail]
prefab = "foes-flat/snail"
at = [32, 2]
[entities.bee]
prefab = "foes-flat/bee"
at = [24, 5]
```

```rust
// At the top of `src/state.rs`:
use crate::kit::{enemy_flat, health};
// In `step`, before the physics:
let told = enemy_flat::step(&mut self.world, step, &self.physics);
for who in told.stomped() {
    self.world.get_mut::<Character2>(who).expect("it has jumped").velocity.y = 16.;
}
// In `step`, after the physics:
let mut hits = told.hits.clone();
hits.extend(health::step(&mut self.world));
enemy_flat::knock(&mut self.world, &hits);
enemy_flat::show(&mut self.world, step, &told);
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    enemy_flat::draw(&self.world, frame);
}
```

One of your own has `enemy_flat = { does = "walks" }`, also charges, hops, waves, swoops, shoots, bites or hunts,
beside its own picture: `agentengine describe enemy_flat`. For a game seen from above take `foe/flat-dungeon`. What
happens when the player's `health.is_down()` is yours: `agentengine recipes checkpoint`.

```sh
agentengine run "step 30; set world/player/transform2/position [6.2, 4]; until world/slime-1/health/lost > 0 --max 60; step 1; expect world/player/character2/velocity/y > 0; expect world/player/health/lost == 0; step 3; shot; set world/player/transform2/position [30.6, 2.5]; until world/player/health/lost > 0 --max 200"
```
