# How do I let somebody talk to the player, with answers to choose from?

<!-- world: space -->
<!-- words: dialogue, dialog, talk, conversation, npc, speak, say, speech, message, sign, read, choices, answer, branching, story, Dialogue Manager, Ink, Yarn Spinner, text box, speech bubble, portrait, press E, typewriter, typewriter effect, letter by letter -->

First `agentengine add system/dialogue character/mage`. What is said is a text file that you can read like a play, and
whoever has a `speaker` can be talked to. The piece shows the box, the face, the letters and the answers, and lets the
world wait.

```text
# In `assets/dialogues/ada.txt`:
== hello
once:
    ada: Oh, a *visitor*! Nobody has come here for years.
else:
    ada: There you are again.
> Have you seen four coins?
    ada: One lies on the stage behind me. [wait 0.3] Take it. [give coin 1]
> Goodbye. [bye]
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
use crate::kit::story::Told;
// In `struct State`:
pub dialogue: Dialogue,
// In `Ok(Self { .. })` of `new`:
dialogue: Dialogue::new(start),
// In `enum Command`:
Talk(dialogue::Wish),
// In `settings`:
dialogue::keys(&mut settings.bindings); // E talks and goes on.
// In place of `send.extend(Gaze::read(&self.world, input).map(Command::Look));`:
send.extend(self.dialogue.read(&self.world, input).into_iter().map(Command::Talk));
if self.dialogue.holds() {
    return; // The keys mean the talk now.
}
send.extend(Gaze::read(&self.world, input).map(Command::Look));
// In `step`, with the other commands:
Command::Talk(wish) => self.dialogue.wish(wish),
// In `step`, after the physics:
for told in self.dialogue.step(&mut self.world, step) {
    match told {
        Told::Give { item, count } if item == "coin" => self.taken += count, // `[give coin 1]` in the text.
        other => step.log(format!("{other:?}")),
    }
}
// In `ui`:
send.extend(self.dialogue.ui(&self.world, ui).into_iter().map(Command::Talk));
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    self.dialogue.draw(&self.world, frame);
}
// In place of `if self.menu || self.is_won() { Mouse::Visible } else { Mouse::Captured }`:
let free = self.menu || self.is_won() || self.dialogue.wants_mouse();
if free { Mouse::Visible } else { Mouse::Captured }
```

E begins the talk and goes on, and the second time Ada greets otherwise. `agentengine describe dialogues` has the whole
language: conditions, values, moods. `agentengine check` finds a name or a jump that leads nowhere. In a flat game
talks can be bubbles, and `system/story` alone reads such files for a look of your own. Tasks that begin and end in a
talk: `agentengine recipes quest`.

```sh
agentengine run "step 5; hold w; step 40; release w; step 5; press e; until dialogue/now/doing == asks --max 400; step 20; shot; act talk/choice-0 click; until taken == 1 --max 400; until dialogue/now/doing != says --max 200; press e; step 60; expect dialogue/now == null; press e; step 100; expect dialogue/now/line/text == 'There you are again.'"
```
