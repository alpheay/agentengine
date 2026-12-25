# How do I keep something between levels, and between games?

<!-- words: DontDestroyOnLoad, persist, persistent, autoload, singleton, global, GameInstance, PlayerPrefs, keep, between scenes, between levels, progress, unlocked, carry over, GameManager, ConfigFile -->

What lies in the state beside `world` stays when the world is made anew. What belongs to the player for ever, such as
open levels, goes to `step.keep`, and no saved game takes it back.

```rust
// In `struct State`:
/// Stays while this game goes on.
pub gold: u32,
/// The most that this player ever had, also in earlier games.
pub best: u32,
// In `new`, before `Ok(..)`:
let best = start.kept("best").unwrap_or(0);
// In `Ok(Self { .. })` of `new`:
gold: 0, best,
// In `enum Command`:
NextLevel,
// In `step`, with the other commands:
Command::NextLevel => {
    self.gold += self.taken;
    if self.gold > self.best {
        self.best = self.gold;
        step.keep("best", self.best);
    }
    // A new world, and with it new coins. A component of the old player can be taken along with `get(..).cloned()`.
    if let Ok(new) = Self::new(&mut step.start(0, None)) {
        *self = Self { gold: self.gold, best: self.best, ..new };
    }
}
// In `ui`:
let text = format!("Gold {}   Best {}", self.gold, self.best);
ui.anchor(Anchor::TopRight).id("gold").panel(|ui| ui.heading(text));
```

The coins of the new level are all there again, and the gold is not lost. After a restart of the program `best` is still
there.

```sh
agentengine run "set taken 4; send next_level; step 2; expect gold == 4; expect best == 4; expect taken == 0; set taken 3; send next_level; step 2; expect gold == 7; shot"
```
