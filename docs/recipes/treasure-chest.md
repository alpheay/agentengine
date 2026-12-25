# How does a chest open and throw out what is in it?

<!-- world: space -->
<!-- words: chest, treasure, loot, open, interact, interactable, use, press E, item, items, pick up, pickup, collect, drop, scatter, coins, gold, reward, IInteractable -->

First `agentengine add system/pickup prop/treasure`. `usable` is for everything that somebody can use: the nearest one
shows its key, and `pickup::touch` says which one was meant. What falls out is taken by walking over it.

```toml
[entities.chest]
prefab = "treasure/chest-gold"
at = [1.5, 0, 2.5]
transform.rotation = [0, 180, 0]
usable = { text = "Open", name = "Old chest", at = [0, 0.7, 0] }
collider = { shape.box.size = [1.1, 0.8, 0.8], offset = [0, 0.4, 0] }
[entities.player]
taker = {}                                  # Takes what it walks over.
```

```rust
// At the top of `src/state.rs`:
use crate::kit::pickup;
use agentengine_game::{Spot, animation::Animator};
use std::collections::BTreeMap;
// In `struct State`:
/// How many of what the player has.
pub bag: BTreeMap<String, u32>,
// In `Ok(Self { .. })` of `new`:
bag: BTreeMap::new(),
// In `enum Command`:
Use,
// In `settings`:
pickup::keys(&mut settings.bindings);
// In `controls`:
if input.pressed("use") {
    send.push(Command::Use);
}
// In `step`, with the other commands:
Command::Use => {
    let it = self.world.find("player").and_then(|who| pickup::touch(&mut self.world, who));
    if let Some(chest) = it.filter(|it| Some(*it) == self.world.find("chest")) {
        self.world.get_mut::<pickup::Usable>(chest).expect("it was just used").on = false; // Only once.
        self.world.get_mut::<Animator>(chest).expect("the prefab has one").play("open", 0.);
        let place = self.world.global(chest);
        step.sound("chest-open", place.origin);
        let before = Spot::Space(place.origin - place.basis.z() * 0.9);
        let all = [("coin".to_owned(), 10), ("crown".to_owned(), 1)];
        for thing in pickup::scatter(&mut self.world, step, &all, before, 3) {
            let own = self.world.get_mut::<pickup::Pickup>(thing).expect("it was just made");
            own.look = format!("treasure/{}", own.what); // The prefab that is seen.
        }
    }
}
// In `step`, after the physics:
for taken in pickup::step(&mut self.world, step) {
    *self.bag.entry(taken.what).or_default() += taken.count;
}
// In `ui`:
if let Some(player) = self.world.find("player") {
    pickup::prompt(&self.world, player, ui);
}
for (what, count) in &self.bag {
    ui.anchor(Anchor::TopLeft).id(what).panel(|ui| ui.label(format!("{count} {what}")));
}
```

The lid swings up, ten coins and a crown jump out and lie around the chest until the player comes. A `pickup` can also
lie in the scene from the start. For a chest with a page to take things from: `agentengine recipes inventory`.

```sh
agentengine run "step 5; hold w; step 40; release w; step 5; ui; press e; step 25; shot; step 60; hold w; until bag/crown there --max 200"
```
