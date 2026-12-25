# How do I show a hand of cards and play one?

<!-- words: card, cards, hand, deck, draw, discard, card game, deckbuilder, collectible card game, Slay the Spire, solitaire, poker, shuffle, mana -->

Draw pile, hand and discard pile are three lists in the state, and a command says which card is played. `ui.clickable`
makes a card out of anything that you draw into it.

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Reflect)]
pub struct Card {
    pub name: String,
    pub cost: u32,
}
// In `struct State`:
pub random: Random,
pub pile: Vec<Card>,
pub hand: Vec<Card>,
pub thrown: Vec<Card>,
pub mana: u32,
// In `new`, before `Ok(..)`:
let mut random = start.random.clone();
let card = |i: u32| Card { name: ["Strike", "Shield", "Fire"][i as usize % 3].into(), cost: 1 + i % 3 };
let mut pile: Vec<Card> = (0..12).map(card).collect();
random.shuffle(&mut pile);
let hand = pile.split_off(7); // The last five.
// In `Ok(Self { .. })` of `new`:
random, pile, hand, thrown: Vec::new(), mana: 3,
// In `enum Command`:
Play(usize),
EndTurn,
// In `step`, with the other commands:
Command::Play(i) if self.hand.get(*i).is_some_and(|card| card.cost <= self.mana) => {
    let card = self.hand.remove(*i);
    self.mana -= card.cost;
    step.log(format!("{} is played", card.name)); // Here it does what it does.
    self.thrown.push(card);
}
Command::Play(_) => {}
Command::EndTurn => {
    self.mana = 3;
    self.thrown.append(&mut self.hand);
    for _ in 0..5 {
        if self.pile.is_empty() {
            self.pile.append(&mut self.thrown);
            self.random.shuffle(&mut self.pile);
        }
        self.hand.extend(self.pile.pop());
    }
}
// In `ui`:
ui.anchor(Anchor::Bottom).offset(0, 20).gap(10).id("hand").row(|ui| {
    for (i, card) in self.hand.iter().enumerate() {
        ui.id(i).width(110).height(150).enabled(card.cost <= self.mana);
        let face = ui.clickable(&card.name, |ui| {
            ui.column(|ui| {
                ui.badge(card.cost.to_string());
                ui.heading(&card.name);
            });
        });
        if face.clicked() {
            send.push(Command::Play(i));
        }
    }
    if ui.button(format!("End turn ({} mana)", self.mana)).clicked() {
        send.push(Command::EndTurn);
    }
});
```

A click plays the card, and those that cost too much are grey. A new turn draws five more, and shuffles when the pile is
empty.

```sh
agentengine run "step 2; shot; send play 0; step 1; expect hand/3 there; expect hand/4 gone; expect thrown/0 there; send end_turn; step 1; expect mana == 3; expect hand/4 there; send end_turn; step 1; expect hand/4 there"
```
