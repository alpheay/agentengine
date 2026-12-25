# How do I make a game seen from above, in which one walks in all directions?

<!-- world: flat -->
<!-- words: top down, top-down, from above, bird's eye, zelda, adventure, rpg, role playing, roguelike, twin stick, eight directions, 8-way, four directions, WASD, no gravity, y sort, y-sort, Input.get_vector, overhead -->

First `agentengine add move/flat-top-down`. Nothing pulls downwards, and `by_y` puts whoever stands lower in the picture
in front. The piece brings the walking, a dash on Shift and crates that can be pushed.

```toml
# In `assets/scenes/garden.toml`:
[values]
plan = """
ssssssssssssssssss
s................s
s...ww......s....s
s...ww..c...s..o.s
s.P.....c...s....s
s...............os
s......o...ww....s
ssssssssssssssssss
"""
[entities.camera]
at = [9, 4]
camera2 = { height = 8, follow = "player", limits = { position = [0, 0], size = [18, 8] } }
[entities.meadow]
at = [9, 4]
shape2 = { form.rect.size = [18, 8], fill = "#7fb069", layer = -9 }
[entities.walls]
at = [0, 0]
solid = {}
tilemap = { sets = ["blocks"], layers = [{ cells = { rows = "$plan", legend = { s = "stone", w = "water", "*" = "." } } }] }
[entities.player]
at = { letter = "P", rows = "$plan" }
character2 = {}
collider2 = { shape.ball.radius = 0.3, offset = [0, 0.15], friction = 0 }
flat_top_down = { player = true, dash = true }
player = { speed = 0, jump = 0 }            # Of the new game: whoever has it takes the coins.
[entities.player.parts.body]                # Your picture, with its pivot at the feet.
walks = {}
shape2 = { form.capsule = { radius = 0.35, height = 1.1 }, fill = "#e8574a", layer = 5, by_y = true }
[entities.crate]
at = { letter = "c", rows = "$plan" }
body2 = { mass = 40, damping = 9, spin_damping = 9 }
collider2.shape.box.size = [0.9, 0.9]
shape2 = { form.rect.size = [0.9, 0.9], fill = "#c98b52", layer = 5, by_y = true }
[entities.coin]
prefab = "coin"
at = { letter = "o", rows = "$plan" }
```

```rust
// At the top of `src/state.rs`:
use crate::kit::flat_top_down::{self, Wish};
// In `enum Command`:
Move(Wish),
// In `settings`:
flat_top_down::keys(&mut settings.bindings); // WASD, arrows and a stick.
// In `controls`:
send.extend(Wish::read(&self.world, input).map(Command::Move));
// In `step`, with the other commands:
Command::Move(wish) => wish.give(&mut self.world),
// In `step`, before the physics:
self.physics.gravity = Vec2::ZERO;
let told = flat_top_down::step(&mut self.world, step);
flat_top_down::show(&mut self.world, step, &told); // Dust and sounds.
```

W A S D walk, and what is pushed slides and stops. `agentengine kits top-down` has finished worlds for it:
`flat/dungeon` with knights and monsters, `flat/town` with houses and people.

```sh
agentengine run --scene garden "step 5; hold d; step 140; shot; expect world/crate-2/transform2/position/x > 9; hold w; step 60; release d; release w; step 30; expect world/player/flat_top_down/doing == stand"
```
