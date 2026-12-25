# How do I make a page for volume, keys and other settings?

<!-- words: settings, options, volume, sound volume, music volume, key bindings, rebind, remap, controls page, InputActionRebinding, audio mixer, AudioServer, accessibility, preferences, slider, toggle, language -->

`ui.preferences` and `ui.keys` draw the rows, and the engine keeps what the player chooses and heeds it. The game writes
no code for saving, volumes or keys.

```rust
// In `struct State`:
pub options: bool,
// In `Ok(Self { .. })` of `new`:
options: false,
// In `enum Command`:
Options(bool),
// In `settings`:
settings.bindings.action("options", ["o"]).label("options", "This page");
// In `controls`:
if input.pressed("options") {
    send.push(Command::Options(true));
}
// In `step`, with the other commands:
Command::Options(open) => self.options = *open,
// In `ui`:
let mut open = self.options;
ui.width(560).modal("Options", &mut open, |ui| {
    ui.preferences(&[Preference::Volume, Preference::Music, Preference::Interface, Preference::Shake]);
    ui.divider();
    ui.max_height(260).scroll(|ui| ui.keys()); // Click one and press another key.
    if ui.button("Done").clicked() {
        ui.close();
    }
});
if self.options && !open {
    send.push(Command::Options(false));
}
```

O opens the page. Half the volume and another key for the jump are still there in the next game. A switch of your own is
`step.keep`, see `agentengine recipes keep-between-levels`.

```sh
agentengine run "press o; step 2; expect options; act options/volume set 0.5; step 1; shot; act options/done click; step 2; expect options == false"
```
