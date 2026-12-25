# How do I let the player take back a move?

<!-- world: flat -->
<!-- words: undo, redo, take back, history, command pattern, UndoRedo, step back, rewind, revert, ctrl+z, puzzle, turn -->

Keep a copy of what a move changes, before it changes it. A state here is cheap to copy, so it can be the whole world:
undo is then one line, and right for every rule that comes later.

```rust
// In `struct State`:
#[reflect(skip)]
pub past: Vec<(World, u32)>,
// In `Ok(Self { .. })` of `new`:
past: Vec::new(),
// In `enum Command`:
Push(i32),
Undo,
// In `settings`:
settings.bindings.action("undo", ["z", "backspace", "pad north"]);
// In `controls`:
if input.pressed("undo") {
    send.push(Command::Undo);
}
// In `step`, with the other commands:
Command::Push(by) => {
    self.past.push((self.world.clone(), self.taken));
    self.world.each::<(&Player, &mut Transform2)>(|_, (_, place)| place.position.x += *by as f32);
}
Command::Undo => {
    if let Some((world, taken)) = self.past.pop() {
        (self.world, self.taken) = (world, taken);
        self.physics = Physics2::new(); // It finds the bodies again by itself.
    }
}
```

Each Z goes back by one move, coins and all. `move/grid` has this for games on a board, with pictures that glide back.

```sh
agentengine run 'step 20; let x = world/player/transform2/position/x; send push 3; step 5; send push 2; step 5; expect taken == 1; press z; step 5; press z; step 5; expect taken == 0; expect world/player/transform2/position/x == $x; shot'
```
