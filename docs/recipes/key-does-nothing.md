# Why does my key do nothing?

<!-- words: jump does not work, key does not work, input does not work, not working, nothing happens, does not respond, unresponsive, button does nothing, click does nothing, no reaction, ignored, stuck, GetKeyDown, OnClick, is_action_just_pressed, _unhandled_input, mouse_filter, EnableInput, raycast target, trace, refuse, why -->

Ask the game: `trace` plays some steps and tells for each key, stick, click and command its way up to where that ends.
What moves by itself is not in it, because the game computes the same ticks once more without the input.

    agentengine trace "press space; step 30"
    agentengine trace --last 5s               # what somebody has just played, also in the window

    space, tick 31: free -> jump -> asked for -> command jump
      command sent, nothing changed
        `player` was in the air

- **eaten by menus/pause**: the interface has used it. `agentengine ui` shows what is open. What lies over the game and
  shall take no key is a `ui.hud(|ui| ..)`.
- **no action has this key**: `settings.bindings` names the keys, and a file `input.toml` replaces them.
- **the game never asked for "jump"**: `controls` has not come to it. Look for a `return` or an `if` before it, and for
  another name: it lists those that were asked for.
- **asked for it, sent no command**: the condition behind it in `controls` is not true.
- **command sent, nothing changed**: `step` has got it and does nothing. The lines below say whether the game is over or
  stands still, whether the figure was in the air, and whether the same works a little later.
- **works after 1 tick**, and still nobody sees it: `agentengine film "press space; step 30"`.

Where a rule of yours says no, say why. It is no part of the state, `trace` prints it, and with `format_args!` the text is
only made when somebody asks:

```rust
// In `struct State`:
/// Ticks until the next shout.
pub rest: u32,
// In `Ok(Self { .. })` of `new`:
rest: 0,
// In `enum Command`:
Shout,
// In `settings`:
settings.bindings.action("shout", ["q"]);
// In `controls`:
if input.pressed("shout") {
    send.push(Command::Shout);
}
// In `step`, before the physics:
self.rest = self.rest.saturating_sub(1);
// In `step`, with the other commands:
Command::Shout if self.rest > 0 => step.refuse("shout", format_args!("no breath, {} ticks left", self.rest)),
Command::Shout => {
    self.rest = 90;
    step.sound("whoosh", ());
}
```

The second shout comes too early, and the answer is `refused: no breath, 79 ticks left`:

```sh
agentengine run "step 20; press q; step 10; trace { press q; step 10 }; expect rest < 75; expect rest > 0"
```
