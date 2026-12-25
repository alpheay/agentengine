# How do I save the game and load it again?

<!-- world: flat -->
<!-- words: save, load, savegame, save game, saved game, save file, serialize, JsonUtility, PlayerPrefs, FileAccess, SaveGame, slot, autosave, quicksave, continue, persist, save the position of the player -->

The whole state is one value that the engine can write, so nobody lists what belongs into a saved game. `step.save` and
`step.load` do it after the tick; a field that a later version adds gets `#[reflect(default)]`, and old games still
load.

```rust
// In `enum Command`:
Save,
Load,
// In `settings`:
settings.bindings.action("save", ["k"]).action("load", ["l"]);
// In `controls`:
if input.pressed("save") {
    send.push(Command::Save);
}
if input.pressed("load") {
    send.push(Command::Load);
}
// In `step`, with the other commands:
Command::Save => {
    step.save("quick"); // Another name is another slot.
    step.sound("click", ());
}
Command::Load => step.load("quick"), // If there is none, nothing happens.
```

K saves, L goes back to that moment, with everybody where they were. Settings and high scores do not belong into it,
because a loaded game would take them back: `step.keep` is for these. `system/saves` has a page for them, with pictures
and places.

```sh
agentengine run 'hold d; step 60; release d; step 30; expect taken == 1; press k; step 2; let x = world/player/transform2/position/x; hold d; step 40; release d; press l; step 2; expect world/player/transform2/position/x == $x; expect taken == 1; shot'
```
