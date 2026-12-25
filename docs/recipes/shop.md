# How do I make a shop?

<!-- words: shop, store, buy, sell, price, prices, money, coins, gold, currency, vendor, purchase, upgrade, upgrades, market, trade, wares -->

What is for sale is a table, what somebody has is a list in the state, and buying is a command that checks the price
again. So nobody can buy without money, whatever the button says.

```rust
// At the end of `src/state.rs`:
struct Ware {
    name: &'static str,
    price: u32,
    /// How often somebody can have it.
    most: usize,
}
const WARES: &[Ware] = &[
    Ware { name: "Boots", price: 8, most: 1 },
    Ware { name: "Potion", price: 3, most: 5 },
    Ware { name: "Crown", price: 90, most: 1 },
];
impl State {
    fn can_buy(&self, ware: &Ware) -> bool {
        self.money >= ware.price && self.owned.iter().filter(|name| *name == ware.name).count() < ware.most
    }
}
// In `struct State`:
pub money: u32,
pub owned: Vec<String>,
pub shop: bool,
// In `Ok(Self { .. })` of `new`:
money: 20, owned: Vec::new(), shop: false,
// In `enum Command`:
Shop(bool),
Buy(String),
// In `controls`:
if input.pressed("b") {
    send.push(Command::Shop(!self.shop));
}
// In `step`, with the other commands:
Command::Shop(open) => self.shop = *open,
Command::Buy(name) => match WARES.iter().find(|ware| ware.name == name.as_str()).filter(|ware| self.can_buy(ware)) {
    Some(ware) => {
        self.money -= ware.price;
        self.owned.push(ware.name.into());
        step.sound("coin", ());
    }
    None => step.log(format!("{name} cannot be bought")),
},
// In `ui`:
if self.shop {
    let mut open = true;
    ui.modal(format!("Shop, {} coins", self.money), &mut open, |ui| {
        for ware in WARES {
            ui.row(|ui| {
                ui.width(260).label(format!("{}, {} coins", ware.name, ware.price));
                if ui.id(ware.name).enabled(self.can_buy(ware)).button("Buy").clicked() {
                    send.push(Command::Buy(ware.name.into()));
                }
            });
        }
    });
    if !open {
        send.push(Command::Shop(false));
    }
}
```

What a thing does is asked where it counts: `self.owned.iter().any(|name| name == "Boots")` before a double jump.
A merchant in the world, with a page of pictures, his own purse and things to sell him: `agentengine recipes merchant`.

```sh
agentengine run "press b; step 2; shot; send buy Potion; send buy Boots; send buy Boots; send buy Crown; step; expect money == 9; expect owned == [Potion, Boots]; press escape; step 2; expect shop == false"
```
