# How do I pause the game and show a menu?

<!-- world: flat -->
<!-- words: pause, menu, escape, resume, quit, Time.timeScale 0, get_tree().paused, SetGamePaused, options, stop the game, modal, dialog, continue, stuck, unstuck -->

A new game has it: Escape sets `menu` in the state. While it is set, `step` calls `step.freeze` and returns before
anything moves, and `ui` shows a `modal`, which takes the keys away from the game. Write your own buttons between those
that are there.

```rust
// In `enum Command`:
/// Back to the beginning of the level, with all coins.
Stuck,
// In `step`, with the other commands:
Command::Stuck => {
    if let Some(player) = self.world.find("player") {
        self.world.get_mut::<Transform2>(player).expect("the scene gives it").position = Vec2::new(3., 4.);
        step.cut(player); // No picture shows it on the way.
    }
    self.menu = false;
}
// In place of `if ui.button("Begin again").clicked() {`:
if ui.button("I am stuck").clicked() {
    send.push(Command::Stuck);
}
if ui.button("Begin again").clicked() {
    send.push(Command::Again);
}
```

In the air Escape stops the player, and `Go on` lets him fall on. `agentengine recipes menus` has a title, levels,
settings and the end of a level around the game.

```sh
agentengine run 'press space; step 6; press escape; step 2; let y = world/player/transform2/position/y; step 60; expect world/player/transform2/position/y == $y; shot; act menu/go-on click; step 60; expect menu == false; expect world/player/character2/on_ground; hold d; step 40; release d; press escape; step 1; act menu/i-am-stuck click; step 2; expect world/player/transform2/position/x < 4'
```
