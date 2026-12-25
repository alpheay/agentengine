# How do I support a gamepad, and show the right button?

<!-- words: gamepad, controller, joystick, joypad, Xbox, PlayStation, Input System, InputAction, Input Map, button prompt, glyph, icon, key icon, vibration, rumble, dead zone, d-pad, stick, input -->

First `agentengine add ui/prompts`. Each action and axis names its keys and its buttons side by side, so nothing else is
needed for a gamepad: `pad south` is A or the cross, by where it is. The piece shows the picture of whatever was used
last.

```rust
// At the top of `src/state.rs`:
use crate::kit::prompts::Prompts;
const HINTS: Prompts = Prompts::new(40.); // How high a picture is.
// In `struct State`:
pub used: u32,
// In `Ok(Self { .. })` of `new`:
used: 0,
// In `enum Command`:
Use,
// In `settings`:
settings.bindings.action("use", ["e", "pad west"]);
// In `controls`:
if input.pressed("use") {
    send.push(Command::Use);
}
// In `step`, with the other commands:
Command::Use => {
    self.used += 1;
    step.rumble(0.4, 0.15);
    step.sound("click", ());
}
// In `ui`:
ui.anchor(Anchor::Bottom).id("hint").panel(|ui| {
    ui.gap(24).row(|ui| {
        HINTS.hint(ui, "right", "Run");
        HINTS.hint(ui, "jump", "Jump");
        HINTS.hint(ui, "use", "Use");
    });
});
```

The hints show keys, and after `press 'pad west'` the buttons of the gamepad. In code `input.device()` tells what is
held. Menus of `ui` work with a gamepad by themselves, and `ui.keys()` lets the player change its buttons. All gamepads
count as one.

```sh
agentengine run "step 2; press e; expect used == 1; press 'pad west'; expect used == 2; step 3; ui; controls; shot"
```
