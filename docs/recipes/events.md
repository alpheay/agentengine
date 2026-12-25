# How do I tell the rest of the game that something has happened?

<!-- world: flat -->
<!-- words: signal, signals, emit, emit_signal, connect, event, events, UnityEvent, delegate, event dispatcher, Action, observer, callback, message, SendMessage, broadcast, listener, subscribe, notify, event bus -->

A function returns what has happened as a list, and `step` hands it to whoever cares, in an order that you can read.
There is nothing to connect, so nothing can stay connected to somebody who is gone.

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Taken { at: Vec2 },
    AllTaken,
}
// In `struct State`:
pub points: u32,
// In `Ok(Self { .. })` of `new`:
points: 0,
// In place of `self.take_coins(step);`:
let events = self.take_coins();
self.score(&events);
for event in &events {
    match event {
        Event::Taken { at } => drop(step.sound("coin", *at)),
        Event::AllTaken => drop(step.sound("win", ())),
    }
}
// In place of `fn take_coins(&mut self, step: &mut Step<Command>) {`:
fn take_coins(&mut self) -> Vec<Event> {
    let player = self.world.find("player").and_then(|who| self.world.get::<Transform2>(who)).cloned();
    let Some(player) = player else { return Vec::new() };
    let mut near = Vec::new();
    self.world.each::<(&Coin, &Transform2)>(|coin, (_, place)| {
        near.extend((place.position.distance_to(player.position) < 0.9).then_some((coin, place.position)));
    });
    let mut events: Vec<Event> = near.iter().map(|(_, at)| Event::Taken { at: *at }).collect();
    for (coin, _) in near {
        self.world.despawn(coin);
        events.extend(self.world.first::<Coin>().is_none().then_some(Event::AllTaken));
    }
    events
}

fn score(&mut self, events: &[Event]) {
    let taken = events.iter().filter(|event| matches!(event, Event::Taken { .. })).count() as u32;
    self.taken += taken;
    self.points += 10 * taken;
}
```

The coin gives ten points and rings. Of something that is solid the physics tells itself, see
`agentengine recipes trigger`.

```sh
agentengine run "hold d; until points == 10 --max 200; expect taken == 1; shot"
```
