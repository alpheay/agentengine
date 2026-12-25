# How do I make a title screen before the game?

<!-- world: flat -->
<!-- words: title screen, main menu, start screen, start button, new game, menu scene, splash, logo, game state, screen, game over, front end -->

Which screen is open is an enum in the state. The world of the level lies behind it already, and goes on without the
player.

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Copy, PartialEq, Reflect)]
pub enum Screen {
    Title,
    Play,
}
// In `struct State`:
pub screen: Screen,
// In `Ok(Self { .. })` of `new`:
screen: Screen::Title,
// In `enum Command`:
Open(Screen),
// In `step`, with the other commands:
Command::Open(screen) => self.screen = *screen,
// In place of `let walk = input.axis("right");`:
if self.screen == Screen::Title {
    return; // Nobody walks yet.
}
let walk = input.axis("right");
// In place of `let coins = self.coins();`:
let coins = self.coins();
if self.screen == Screen::Title {
    ui.anchor(Anchor::Center).width(380).gap(14).id("title").column(|ui| {
        ui.text_align(ui::Align::Center).title("The six coins");
        if ui.primary().autofocus().button("Play").clicked() {
            send.push(Command::Open(Screen::Play));
        }
        if ui.button("Quit").clicked() {
            send.push(Command::Quit);
        }
    });
    return;
}
// At the top of `src/state.rs`:
use agentengine_game::ui;
```

The title stands over the level, and with Play the game begins. A test that starts in the level sends
`Open(Screen::Play)` first. `agentengine recipes menus` has more than this: levels, saved games, settings and people.

```sh
agentengine run "step 30; expect screen == title; shot; act title/play click; step 40; expect screen == play; expect world/player/character2/on_ground"
```
