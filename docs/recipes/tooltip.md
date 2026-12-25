# How do I show a tooltip?

<!-- words: tooltip, tool tip, hint, hover, help text, info box, IPointerEnterHandler, tooltip_text, item description, on hover, details -->

`tip` gives the next widget one line, and `tooltip` a box with whatever you put into it. Both come after a moment, also
for somebody who goes through the page with keys or a gamepad.

```rust
// In `ui`:
ui.anchor(Anchor::BottomRight).id("bag").panel(|ui| {
    ui.row(|ui| {
        if ui.tip("Drink it to get well").button("Potion").clicked() {
            send.push(Command::Again); // Yours would be a command to drink it.
        }
        let sword = ui.button("Sword");
        ui.tooltip(&sword, |ui| {
            ui.heading("Old sword");
            ui.label("Harm 12, a blow every half second");
            ui.color(Color::hex(0x8fd694ff)).label("Twice as strong against bones");
        });
    });
});
```

Go to the sword with the keys or the mouse and wait half a second.

```sh
agentengine run "step 1; act bag/sword focus; step 60; shot; ui bag; expect taken == 0"
```
