# How do I keep a list of high scores?

<!-- words: high score, highscore, leaderboard, scores, best, ranking, table, top ten, PlayerPrefs, save score, record, hall of fame -->

`step.keep` writes any value into the folder of the player, and `start.kept` reads it in the next game. Put the list
into the state, too, so that the page can show it.

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Reflect)]
pub struct Score {
    pub name: String,
    pub points: u32,
}
// In `struct State`:
pub scores: Vec<Score>,
// In `new`, before `Ok(..)`:
let scores = start.kept("scores").unwrap_or_default();
// In `Ok(Self { .. })` of `new`:
scores,
// In `enum Command`:
Score { name: String, points: u32 },
// In `step`, with the other commands:
Command::Score { name, points } => {
    let at = self.scores.partition_point(|score| score.points >= *points);
    self.scores.insert(at, Score { name: name.clone(), points: *points });
    self.scores.truncate(5);
    step.keep("scores", self.scores.clone());
}
// In `ui`:
ui.anchor(Anchor::Right).width(300).id("scores").panel(|ui| {
    ui.heading("Best of all");
    for (i, score) in self.scores.iter().enumerate() {
        ui.id(i).row(|ui| {
            ui.label(format!("{}. {}", i + 1, score.name));
            ui.spacer();
            ui.label(score.points.to_string());
        });
    }
});
```

The list is sorted, has five lines at most, and is there again after a restart. `agentengine help run` tells how
`--player FILE` lets you try it.

```sh
agentengine run "send score name=Ada points=70; send score name=Bo points=90; send score name=Cy points=70; step 1; expect scores/0/name == Bo; expect scores/1/name == Ada; expect scores/2/name == Cy; shot"
```
