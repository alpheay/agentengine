# How do I make enemies that see me, hunt me and fight back?

<!-- world: space -->
<!-- words: enemy, enemies, AI, opponent, monster, foe, NPC enemy, guard, stealth, sneak, sight, hearing, hunt, chase, attack, difficulty, behaviour tree, Behavior Tree, AIController, AI Perception, NavMeshAgent enemy, zombie, skeleton, archer, Souls -->

First `agentengine add system/enemy foe/undead character/knight feel/hit`. An `enemy` looks and listens, goes its round,
hunts whom it finds, takes turns with its friends in attacking, searches when it has lost you, and may flee.

```toml
# In place of the old one, all of it:
[entities.player]
prefab = "knight"
at = [0, 0, 6]
player = { speed = 4, jump = 1 }
health = { most = 100, team = "us", mercy = 20 }
fighter = { player = true, harm = 14 }
guard = {}

[entities.skeleton]
prefab = "foes/skeleton"
at = [[2, 0, -4], [-3, 0, -4]]
transform.rotation = [0, 180, 0]                  # Without it they look away from the player, to -Z.
[entities.warrior]
prefab = "foes/skeleton-warrior"
at = [-6, 0, -10]
enemy = { patrol = [[-6, 0, -10], [2, 0, -10]] }  # It walks there and back until it sees or hears somebody.
[entities.battle]
battle = { level = "normal", attackers = 2 }      # Two strike at a time, the others wait around you.
```

```rust
// At the top of `src/state.rs`:
use crate::kit::enemy;
use crate::kit::fight::{self, Wish};
use crate::kit::{health, hit, shoot};
// In `settings`:
Wish::keys(&mut settings.bindings);
// In `enum Command`:
Fight(Wish),
// In `controls`:
send.extend(Wish::read(&self.world, input).map(Command::Fight));
// In `step`, with the other commands:
Command::Fight(wish) => wish.give(&mut self.world),
// In `step`, before the physics:
let told = enemy::step(&mut self.world, step, &self.physics);
// In `step`, after the physics:
let mut hits = fight::step(&mut self.world, step, &self.physics);
hits.extend(shoot::step(&mut self.world, step, &self.physics));
hits.extend(health::step(&mut self.world));
enemy::show(&mut self.world, step, &told);
hits.extend(told.hits);
hit::show(&mut self.world, step, &hits);
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    enemy::draw(&self.world, frame); // "?" and "!" above their heads.
}
```

One of your own is anybody with `character`, `health`, `fighter` and `enemy = { level = "easy", courage = 0.2 }`. To
sneak past them write `sight = 8, angle = 90, hears = 0`; `agentengine describe enemy` has all numbers. Others come
with `foe/bandits`, `foe/beasts` and `foe/machines`, and a flat game takes `system/enemy-flat`.

```sh
agentengine run "until world/player/health/lost > 0 --max 1200; shot; repeat 10 { press 'mouse left'; step 25 }; expect world/skeleton-*/health/lost > 0"
```
