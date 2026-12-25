# How do I let the player fight with a sword?

<!-- world: space -->
<!-- words: melee, sword, fight, combat, attack, hit, hitbox, hurtbox, weapon, combo, block, parry, enemy, health, strike, animation event, OnCollisionEnter, damage, Souls, skeleton -->

First `agentengine add system/fight feel/hit feel/numbers character/knight character/skeleton-warrior`. A `fighter`
strikes with what is in its hand, and hurts where the blade really passes. A `rival` walks up and does the same by
itself.

```toml
# In place of the old one, all of it:
[entities.player]
prefab = "knight"
at = [0, 0, 6]
player = { speed = 4, jump = 1 }
health = { most = 100, team = "us", mercy = 20 }
fighter = { player = true, harm = 12 }

[entities.bones]
prefab = "skeleton-warrior"
at = [0, 0, 1]
health = { most = 40, team = "bones" }
fighter = { harm = 8 }
rival = {}
surface = "bone"
```

```rust
// At the top of `src/state.rs`:
use crate::kit::fight::{self, Wish};
use crate::kit::{health, hit, numbers};
// In `settings`:
Wish::keys(&mut settings.bindings);
// In `enum Command`:
Fight(Wish),
// In `controls`:
send.extend(Wish::read(&self.world, input).map(Command::Fight));
// In `step`, with the other commands:
Command::Fight(wish) => wish.give(&mut self.world),
// In `step`, after the physics:
let mut hits = fight::step(&mut self.world, step, &self.physics);
hits.extend(health::step(&mut self.world));
hit::show(&mut self.world, step, &hits);
numbers::show(&mut self.world, step.tick, &hits);
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    numbers::draw(&self.world, frame);
}
```

The left button strikes, again for a chain, Q strikes hard, the right one blocks. In place of
`keys.axis("turn", ["q/e", ..])` write only `"pad right x"`, so that Q does not also turn the camera. For guns take
`system/shoot`, and for opponents that see, hide and take turns `agentengine recipes enemy`.

```sh
agentengine run "until world/player/health/lost > 0 --max 1200; repeat 3 { press 'mouse left'; step 25 }; shot; repeat 12 { press 'mouse left'; step 35 }; expect world/bones*/health/lost > 0"
```
