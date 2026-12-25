# How do I give my game all its menus: title, levels, pause, settings, won and lost?

<!-- world: flat -->
<!-- words: menus, main menu, level select, level selection, credits, victory screen, win screen, you win, game over, results, stars, options menu, continue, UMG, Canvas, front end, complete game, loading screen -->

First `agentengine add system/menus`. All pages are one field of the state, `assets/menus.toml` has the name of the
game, the levels and every text, and your code only says when a level is won or lost. It takes the place of the small
menu that a new game has.

```rust
// At the top of `src/state.rs`:
use crate::kit::menus::{self, Menus, Outcome};
// In place of `pub menu: bool,`:
pub menus: Menus,
// In place of `Ok(Self { world, physics: Physics2::new(), taken: 0, menu: false })`:
Ok(Self { world, physics: Physics2::new(), taken: 0, menus: Menus::new(start) })
// In place of `Menu(bool),`:
Menu(menus::Command),
// In `settings`:
menus::settings(settings);
// In place of `Command::Menu(open) => self.menu = *open,`:
Command::Menu(command) => self.menus.obey(command, step),
// In place of `if self.menu {`:
if self.menus.step(&mut self.world, step) {
    (self.physics, self.taken) = (Physics2::new(), 0); // It is another world now: a level from its beginning.
}
if self.menus.is_paused() {
    return;
}
// In `step`, after the physics:
if self.world.first::<Coin>().is_none() {
    let time = self.menus.played;
    self.menus.win(step, Outcome::new().count("Coins", self.taken).time(time).stars(if time < 40. { 3 } else { 2 }));
}
// In place of `let walk = input.axis("right");`:
if !self.menus.controls(input, send, Command::Menu) {
    return; // A page is open.
}
let walk = input.axis("right");
// In place of `if input.pressed("menu") {`:
// The pages have a key of their own: Escape, P or Start.
// In place of `if self.is_won() {`:
// The page with the stars says it.
// In place of `if self.menu {`:
self.menus.ui(ui, send, Command::Menu);
```

The game begins with its title, Escape pauses, and with the last coin the level is won: the lines count up, and the best
time stays with the player. Tests go right into a level with `agentengine run --scene main`.

```sh
agentengine run "step 90; expect menus/page == title; send menu {play: main}; until menus/page == game --max 200; step 60; press escape; step 20; expect menus/page == pause; press escape; step 60; expect menus/page == game; set world/coin-1/transform2/position [3, 3]; step 5; expect taken == 1"
agentengine run --scene main "step 30; set world/coin-1/transform2/position [3, 3]; set world/coin-2/transform2/position [3, 3]; set world/coin-3/transform2/position [3, 3]; set world/coin-4/transform2/position [3, 3]; set world/coin-5/transform2/position [3, 3]; set world/coin-6/transform2/position [3, 3]; step 200; expect menus/page == end; shot"
```
