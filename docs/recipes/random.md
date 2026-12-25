# How do I use random numbers without surprises?

<!-- words: random, Random.Range, randf, randi, rand, seed, dice, chance, probability, shuffle, pick, deterministic, rng, noise, variance -->

Random numbers come from a `Random` in the state, never from a crate or the clock. Then a replay, a saved game and a
test draw the same ones, and `--seed 7` makes another game.

```rust
// In `struct State`:
pub random: Random,
pub loot: Random,
pub last: Vec<String>,
// In `new`, before `Ok(..)`:
let mut random = start.random.clone();
// A sequence of its own for each system. A new use in one of them does not change the others then.
let loot = random.fork("loot");
// In `Ok(Self { .. })` of `new`:
random, loot, last: Vec::new(),
// In `enum Command`:
Roll,
// In `step`, with the other commands:
Command::Roll => {
    let die = self.random.whole(1, 6); // Both included.
    let near = self.random.range(-1., 1.);
    let mut deck = vec!["ace", "king", "queen"];
    self.random.shuffle(&mut deck);
    let found = if self.loot.chance(0.1) { "a sword" } else { "nothing" };
    let side = self.loot.pick(&["left", "right"]).copied().unwrap_or("left");
    self.last = vec![die.to_string(), format!("{near:.2}"), deck[0].into(), found.into(), side.into()];
    step.log(self.last.join(", "));
}
// In `ui`:
ui.anchor(Anchor::TopRight).id("roll").panel(|ui| ui.label(self.last.join("   ")));
```

Each roll is different, and with the same seed the same five rolls come again.

```sh
agentengine run "send roll; step 1; expect last/2 in [ace,king,queen]; send roll; step 1; shot"
```
