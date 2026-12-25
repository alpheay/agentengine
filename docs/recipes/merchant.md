# How do I put a merchant in the world who buys and sells?

<!-- world: space -->
<!-- words: merchant, trader, trade, npc shop, vendor, shopkeeper, sell items, buy items, haggle, price, gold, wares, stock, restock, shop ui -->

First `agentengine add system/shop prop/items character/mage`. Whoever has a `shop` sells what is in the own `bag` and
pays for what the player brings, and the piece makes the page with both sides, prices and purses.

```toml
[entities.player]
health = { most = 100, team = "us" }
taker = {}
bag = { player = true, purse = { coin = 100 }, things = ["gem", { item = "apple", count = 3 }] }
[entities.ada]
prefab = "mage"
at = [1.2, 0, 2.6]
transform.rotation = [0, 180, 0]
usable = { text = "Trade", name = "Ada's Wares", at = [0, 1.9, 0] }
shop = { asks = 1.2, pays = 0.5, again = 300 }     # Her prices, and all is there again after 5 minutes.
bag = { places = 20, purse = { coin = 200 }, things = ["sword", "helmet", { item = "healing-potion", count = 5 }] }
```


```rust
// At the top of `src/state.rs`:
use crate::kit::inventory::{self, Wish as Hand};
use crate::kit::pickup;
use crate::kit::shop::{self, Wish as Trade};
// In `enum Command`:
Bag(Hand),
Trade(Trade),
Use,
// In `settings`:
Hand::keys(&mut settings.bindings); // Tab or I opens the bag.
pickup::keys(&mut settings.bindings);
// In place of `send.extend(Gaze::read(&self.world, input).map(Command::Look));`:
send.extend(Hand::read(&self.world, input).into_iter().map(Command::Bag));
if inventory::is_open(&self.world) || shop::is_open(&self.world) {
    return; // The page has the keys for itself.
}
if input.pressed("use") {
    send.push(Command::Use);
}
send.extend(Gaze::read(&self.world, input).map(Command::Look));
// In place of `if self.menu || self.is_won() { Mouse::Visible } else { Mouse::Captured }`:
let page = inventory::is_open(&self.world) || shop::is_open(&self.world);
if self.menu || self.is_won() || page { Mouse::Visible } else { Mouse::Captured }
// In `step`, with the other commands:
Command::Bag(wish) => wish.give(&mut self.world),
Command::Trade(wish) => wish.give(&mut self.world),
Command::Use => {
    let who = self.world.find("player");
    who.and_then(|who| pickup::touch(&mut self.world, who));
}
// In `step`, after the physics:
for done in shop::step(&mut self.world, step) {
    step.log(json!({"shop": format!("{:?} {} {} for {}", done.what, done.count, done.item, done.price)}));
}
inventory::step(&mut self.world, step);
// In `ui`:
let (mut hand, mut trade) = (Vec::new(), Vec::new());
if !shop::is_open(&self.world) {
    inventory::ui(&self.world, ui, &mut hand);
    if let Some(player) = self.world.find("player").filter(|_| !inventory::is_open(&self.world)) {
        pickup::prompt(&self.world, player, ui);
    }
}
shop::ui(&self.world, ui, &mut trade);
send.extend(hand.into_iter().map(Command::Bag));
send.extend(trade.into_iter().map(Command::Trade));
```

E beside her opens the page. `wants = ["gem"]` in `shop` says what she takes, `says = { greets = "..", poor = ".." }`
what she says, and a thing without a price in its file is never for sale. A shop that is only a list with buttons
needs no piece: `agentengine recipes shop`.

```sh
agentengine run "step 5; hold w; step 40; release w; step 5; press e; step 40; shot; act shop/place-1000/slot-1000 double_click; step 5; act shop/place-0/slot-0 double_click; step 5; expect world/player/bag/purse/coin == 78; expect world/ada/bag/purse/coin == 222; press e; step 5; ui"
```

