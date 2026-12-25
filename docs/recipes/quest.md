# How do I give the player tasks, with a list, marks and a reward?

<!-- world: space -->
<!-- words: quest, quests, mission, task, objective, goal, journal, quest log, quest giver, tracker, marker, waypoint, reward, fetch quest, story, RPG, achievement, npc quest, give a quest -->

First `agentengine add system/quest character/mage`. A task is a file, a talk begins and ends it, and the piece shows
the list, a mark over the place where one has to go, a journal with J and a short celebration.

```toml
# In `assets/quests/coins.toml`:
title = "Three lost coins"
about = "Ada had them a moment ago."
giver = "ada"                               # The name of an entity. A `!` stands over the head while it is new.
reward = { crown = 1 }
[[steps]]                                   # Also `go = "stage"`, `bring`, `defeat`, or `when = "door/opens/open"`.
collect = "coin"
count = 3
text = "Find Ada's coins"
[[steps]]
talk = "ada"
text = "Go back to Ada"
```

```text
# In `assets/dialogues/ada.txt`:
== hello
if quest.coins.ready == "ada":
    ada: All three! *Thank* you.
    -> end
if quest.coins.open:
    ada: They must lie around here somewhere.
    -> end
if quest.coins.done:
    ada: It is good to see you.
    -> end
ada: I have lost three coins. Will you look for them?
> I will find them.
    [quest coins]
> Not today. [bye]
```

```toml
[entities.ada]
prefab = "mage"
at = [1.6, 0, 2.6]
speaker = { name = "Ada", talk = "ada", color = "#8d6bd1" }
```

```rust
// At the top of `src/state.rs`:
use crate::kit::dialogue::{self, Dialogue};
use crate::kit::quest::{self, News, Quests};
// In `struct State`:
pub dialogue: Dialogue,
pub quests: Quests,
// In `Ok(Self { .. })` of `new`:
dialogue: Dialogue::new(start), quests: Quests::default(),
// In `enum Command`:
Talk(dialogue::Wish),
Task(quest::Wish),
// In `settings`:
dialogue::keys(&mut settings.bindings); // E talks and goes on.
quest::keys(&mut settings.bindings); // J is the journal.
// In place of `send.extend(Gaze::read(&self.world, input).map(Command::Look));`:
send.extend(self.dialogue.read(&self.world, input).into_iter().map(Command::Talk));
send.extend(self.quests.read(input).into_iter().map(Command::Task));
if self.dialogue.holds() || self.quests.holds() {
    return; // The keys mean the talk or the journal now.
}
send.extend(Gaze::read(&self.world, input).map(Command::Look));
// In `step`, with the other commands:
Command::Talk(wish) => self.dialogue.wish(wish),
Command::Task(wish) => self.quests.wish(wish),
// In place of `self.take_coins(step);`:
let before = self.taken;
self.take_coins(step);
self.quests.count(&self.world, "coin", self.taken - before);
let told = self.dialogue.step(&mut self.world, step);
for news in self.quests.step(&mut self.world, step, &mut self.dialogue, &told) {
    if let News::Give { item, count } = news {
        step.log(json!({"gets": item, "count": count})); // The reward.
    }
}
// In `ui`:
send.extend(self.dialogue.ui(&self.world, ui).into_iter().map(Command::Talk));
send.extend(self.quests.ui(&self.world, ui).into_iter().map(Command::Task));
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    self.quests.draw(&self.world, frame);
    self.dialogue.draw(&self.world, frame);
}
// In place of `if self.menu || self.is_won() { Mouse::Visible } else { Mouse::Captured }`:
let page = self.quests.holds() || self.dialogue.wants_mouse();
if self.menu || self.is_won() || page { Mouse::Visible } else { Mouse::Captured }
```

`when` takes any condition over the state of the world, and with `also = true` two steps go on together. Several tasks
can run at a time, and all is in the state, so it is saved with the game.

```sh
agentengine run "step 5; hold w; step 40; release w; step 5; press e; until dialogue/now/doing == asks --max 400; act talk/choice-0 click; until dialogue/now == null --max 200; step 60; set world/player/transform/position [0, 0, 2]; step 5; set world/player/transform/position [-7, 0, -7]; step 5; set world/player/transform/position [10, 0, 5]; step 5; expect quests/all/coins/counts/coin == 3; set world/player/transform/position [0.6, 0, 5]; step 60; shot; hold w; step 20; release w; press e; step 100; press e; until quests/all/coins/state == done --max 600"
```
