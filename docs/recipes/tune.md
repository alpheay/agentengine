# How does a person try out values with sliders while the game runs?

<!-- words: tune, tuning, slider, sliders, Inspector while playing, game feel, feels right, tweak, balance by hand, dials, live edit, Remote inspector, export_range -->

F1 in the window opens a panel with every value of the game. A few that are worth trying out come first when
`dials.toml` names them. It lies beside `Cargo.toml`:

```text
ask = "Run and jump over the first gap. Is the hero light and still exact?"
[[dial]]
name = "Run speed"
path = "world/player/player/speed"      # As `state` shows it, or `tune.toml/speed` for a table.
min = 3
max = 12
hint = "Watch whether you still stop where you want."
```

A slider goes from the least to the most that the field allows, and the comment of the field is its help. So write both
where the field is:

```rust
// At the end of `src/state.rs`:
/// How somebody dashes.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Dash {
    /// In tiles. The gap in the first level is 4 wide.
    #[reflect(min = 1, max = 8)]
    pub far: f32,
}
// In `types`:
types.add::<Dash>();
```

`agentengine tune` opens the window at the moment in which the game is, for somebody to play. `Save` in the panel writes
each value to the line where it comes from. Afterwards ask what came of it. An agent alone does the same with `tune
PATH VALUE` and `tune --save`; what `set` changes is written nowhere.

```sh
agentengine run "set world/player/dash {far: 4}; step 1; expect world/player/dash/far == 4"
agentengine tune world/player/player/speed 9
agentengine tune --changes
agentengine tune --undo
```
