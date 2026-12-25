# How do I give the player a bag with things, and chests to take them from?

<!-- world: space -->
<!-- words: inventory, bag, backpack, items, item, equipment, equip, slots, hotbar, stack, drag and drop, potion, wear, container, loot, ItemData, inventory UI, grid inventory -->

First `agentengine add system/inventory prop/items`. A thing is a file in `assets/items`, whoever has a `bag` has
things, and the piece brings the page with places, stacks, weight, wearing and eating. `prop/items` has 56 things with
pictures.

```toml
[entities.player]
health = { most = 100, lost = 60, team = "us" }
taker = {}                                  # Takes what it walks over.
bag = { player = true, purse = { coin = 10 }, things = ["sword", { item = "healing-potion", count = 3 }] }
[entities.chest]                            # What has a `bag` and is `usable` opens beside the own.
prefab = "treasure/chest"
at = [1.5, 0, 2.5]
transform.rotation = [0, 180, 0]
usable = { text = "Open", name = "Old chest", at = [0, 0.7, 0] }
bag = { places = 10, things = [{ item = "coin", count = 30 }, "helmet", "bow"] }
[entities.loot]
prefab = "pickup"
at = [0, 0, 3]
pickup.what = "round-shield"
```


```rust
// At the top of `src/state.rs`:
use crate::kit::inventory::{self, Wish as Hand};
use crate::kit::{health, pickup};
// In `enum Command`:
Bag(Hand),
Use,
// In `settings`:
Hand::keys(&mut settings.bindings); // Tab or I opens the bag, 1 to 9 are the quick places.
pickup::keys(&mut settings.bindings);
// In place of `send.extend(Gaze::read(&self.world, input).map(Command::Look));`:
send.extend(Hand::read(&self.world, input).into_iter().map(Command::Bag));
if inventory::is_open(&self.world) {
    return; // The page has the keys for itself.
}
if input.pressed("use") {
    send.push(Command::Use);
}
send.extend(Gaze::read(&self.world, input).map(Command::Look));
// In place of `if self.menu || self.is_won() { Mouse::Visible } else { Mouse::Captured }`:
let free = self.menu || self.is_won() || inventory::is_open(&self.world);
if free { Mouse::Visible } else { Mouse::Captured }
// In `step`, with the other commands:
Command::Bag(wish) => wish.give(&mut self.world),
Command::Use => {
    let who = self.world.find("player");
    who.and_then(|who| pickup::touch(&mut self.world, who));
}
// In `step`, after the physics:
health::step(&mut self.world);
for done in inventory::step(&mut self.world, step) {
    step.log(json!({"bag": format!("{:?} {}", done.what, done.item)}));
}
// In `ui`:
let mut wishes = Vec::new();
inventory::bar(&self.world, ui, &mut wishes);
inventory::ui(&self.world, ui, &mut wishes);
send.extend(wishes.into_iter().map(Command::Bag));
if let Some(player) = self.world.find("player").filter(|_| !inventory::is_open(&self.world)) {
    pickup::prompt(&self.world, player, ui);
}
```

E opens the chest beside the bag, and Tab only the bag. Things go over with two clicks or by dragging, and what can
be worn goes on by itself where nothing is worn yet: the shield on the ground, the helmet from the chest. A thing of
your own is one file, such as `assets/items/moon-flute.toml`: `agentengine describe Item` has all that it can say.

```sh
agentengine run "step 5; hold w; step 40; release w; step 5; expect world/player/bag/worn/other/item == round-shield; press e; step 30; act bag/all click; step 5; expect world/player/bag/purse/coin == 40; expect world/player/bag/worn/head/item == helmet; press tab; step 20; shot"
```

