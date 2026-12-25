# How do I make a game in turns on a board?

<!-- world: flat -->
<!-- words: turn based, turn-based, turns, grid, grid movement, tile based, board, board game, chess, tactics, roguelike, sokoban, puzzle, cell, hex, player turn, enemy turn, turn order, step by step, push block, snake, grid movement, move on a grid -->

First `agentengine add move/grid`. A map of letters is the board and what stands on it. Each step from cell to cell is
one turn, and after the turn of the player it is that of the others.

```toml
# In `assets/scenes/puzzle.toml`:
[values]
map = """
########
#...o..#
#.@.b..#
#.....e#
########
"""
[entities.camera]
at = [4, 2.5]
camera2 = { height = 6, background = "#e9d8a6" }
[entities.board]
at = [0, 0]
grid = { rows = "$map" }
[entities.wall]
at = { letter = "#", rows = "$map" }
shape2 = { form.rect.size = [1, 1], fill = "#46a267" }
[entities.goal]
prefab = "coin"
at = { letter = "o", rows = "$map" }
[entities.crate]
at = { letter = "b", rows = "$map" }
on_grid = { pushable = true, hop = 0 }
shape2 = { form.rect.size = [0.85, 0.85], fill = "#c98b52", layer = 1 }
[entities.hero]
at = { letter = "@", rows = "$map" }
on_grid = { player = true, pushes = 1 }
player = { speed = 0, jump = 0 }             # For `take_coins` of a new game.
parts.body.shape2 = { form.capsule = { radius = 0.3, height = 0.8 }, fill = "#4dbb8a", layer = 2 }
[entities.foe]
at = { letter = "e", rows = "$map" }
on_grid = {}
parts.body.shape2 = { form.capsule = { radius = 0.3, height = 0.8 }, fill = "#8a5ad0", layer = 2 }
```

```rust
// At the top of `src/state.rs`:
use crate::kit::grid::{self, OnGrid, Wish};
// In place of `let world = start.load("main")?;`:
let mut world = start.load("puzzle")?;
grid::settle(&mut world);
// In `struct State`:
pub turns: u32,
// In `Ok(Self { .. })` of `new`:
turns: 0,
// In `settings`:
grid::keys(&mut settings.bindings);
// In `enum Command`:
Move(Wish),
// In `controls`:
send.extend(Wish::read(&self.world, input).map(Command::Move));
// In `step`, with the other commands:
Command::Move(wish) => wish.give(&mut self.world),
// In `step`, before the physics:
let hero = self.world.find("hero");
let events = grid::step(&mut self.world, step);
if events.iter().any(|event| Some(event.who) == hero && event.has_moved()) {
    self.turns += 1;
    // Now the others: one step towards the hero.
    let to = hero.and_then(|hero| self.world.get::<OnGrid>(hero)?.cell);
    if let (Some(foe), Some(to)) = (self.world.find("foe"), to)
        && let Some(way) = grid::path(&self.world, foe, to)
    {
        grid::walk(&mut self.world, foe, &way[..way.len().min(1)]);
    }
}
```

`grid::reach` marks where somebody can go, `History` takes turns back. In space the same map carries figures.

```sh
agentengine run --scene puzzle "step 5; press d; step 40; expect turns == 1; press d; step 40; shot; expect turns == 2"
```
