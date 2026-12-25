# How do I drop loot, some of it more often?

<!-- words: loot, drop, drops, weighted random, weight, rarity, rare, common, chest, gacha, table, probability, reward, DropTable, percent, drop a key, enemy drops -->

Write the table into a file as names with weights, add the weights up, and draw a number below the sum. The numbers do
not need to make 100, so one more line changes nothing else.

```rust
// At the top of `src/state.rs`:
/// `assets/loot.toml`, which the running game reads again after a change.
#[derive(Clone, Reflect)]
pub struct Loot {
    pub crates: Vec<Drop>,
}
#[derive(Clone, Reflect)]
pub struct Drop {
    pub what: String,
    #[reflect(min = 0)]
    pub weight: f64,
}
static LOOT: Tuning<Loot> = Tuning::new(
    "assets/loot.toml",
    r#"crates = [{ what = "nothing", weight = 60 }, { what = "coin", weight = 35 }, { what = "crate", weight = 5 }]"#,
);
// In `settings`:
settings.tables.push(&LOOT);
// In `struct State`:
pub random: Random,
pub drops: Vec<String>,
// In `new`, before `Ok(..)`:
let random = start.random.clone();
// In `Ok(Self { .. })` of `new`:
random, drops: Vec::new(),
// In `enum Command`:
Open,
// In `step`, with the other commands:
Command::Open => {
    let mut left = self.random.range(0., LOOT.crates.iter().map(|drop| drop.weight).sum());
    let drop = LOOT.crates.iter().find(|drop| {
        left -= drop.weight;
        left < 0.
    });
    if let Some(drop) = drop.filter(|drop| drop.what != "nothing") {
        step.spawn(&mut self.world, &drop.what, "loot", Vec2::new(6. + self.drops.len() as f32, 6.));
        self.drops.push(drop.what.clone());
    }
}
```

After 40 boxes there are many coins and one or two crates.

```sh
agentengine run "repeat 40 { send open; step 1 }; expect drops/3 there; expect drops/39 gone; shot"
```
