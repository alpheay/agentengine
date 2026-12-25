# How does a door open only for whoever has the key?

<!-- world: space -->
<!-- words: lock, locked, unlock, key, keycard, gate, chest, open, opens, needs, inventory, interact, use, item -->

First `agentengine add level/doors`. A door is an entity with `opens`; the keys that somebody has are a list in the
state, so they are saved with everything else. A door with a lock says which key it wants.

```toml
[entities.door]                             # At its hinge.
at = [-0.7, 0, 2]
body.kind = "kinematic"
collider = { shape.box.size = [1.4, 2.2, 0.1], offset = [0.7, 1.1, 0] }
opens = { by = "hand", key = "gold", turn = [0, 105, 0], away = true, sounds = ["door-open", "door-close"] }
parts.leaf = { at = [0.7, 1.1, 0], mesh.box.size = [1.4, 2.2, 0.1], material.color = "#8a5a35" }
```

```rust
// At the top of `src/state.rs`:
use crate::kit::doors;
// In `struct State`:
pub keys: Vec<String>,
// In `Ok(Self { .. })` of `new`:
keys: Vec::new(),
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
    let keys: Vec<&str> = self.keys.iter().map(String::as_str).collect();
    let near = self.world.find("player").and_then(|who| doors::nearest(&self.world, who));
    if let Some(doors::Touch::Locked(key)) = near.map(|it| doors::touch(&mut self.world, step, it, &keys)) {
        step.log(format!("It wants the key {key}"));
    }
}
// In `step`, before the physics:
doors::step(&mut self.world, step, &self.physics);
```

Whoever takes a key does `self.keys.push("gold".into())`. Without the key E only rattles, with it the door swings away.

```sh
agentengine run "hold w; step 40; release w; press e; step 60; expect world/door/opens/open == 0; set keys [gold]; press e; step 90; expect world/door/opens/open > 0.9; shot"
```
