# Where do I put the numbers of my weapons, enemies and levels?

<!-- words: ScriptableObject, Scriptable Object, resource, Resource, tres, data table, DataTable, DataAsset, config, balance, balancing, stats, database, items, constants, tuning, exported variable, SerializeField, Inspector -->

In a file of your own below `assets`, read into a struct. The running game takes a change over at once, and a wrong name
or number is told with its line.

```toml
# In `assets/weapons.toml`:
[dagger]
harm = 4
every = 12
[hammer]
harm = 30
every = 70
heavy = true
```

```rust
// At the top of `src/state.rs`:
use std::collections::BTreeMap;
#[derive(Clone, Reflect)]
pub struct Weapon {
    #[reflect(min = 0)]
    pub harm: f32,
    /// Ticks from one blow to the next.
    pub every: u32,
    #[reflect(default)]
    pub heavy: bool,
}
static WEAPONS: Tuning<BTreeMap<String, Weapon>> =
    Tuning::new("assets/weapons.toml", include_str!("../assets/weapons.toml"));
// In `settings`:
settings.tables.push(&WEAPONS);
// In `struct State`:
/// Only the name. The numbers stay in the file.
pub weapon: String,
// In `Ok(Self { .. })` of `new`:
weapon: "dagger".into(),
// In `ui`:
if let Some(weapon) = WEAPONS.get().get(&self.weapon) {
    let each_second = weapon.harm * 60. / weapon.every as f32;
    ui.anchor(Anchor::TopRight).id("weapon").panel(|ui| ui.label(format!("{}: {each_second:.0} a second", self.weapon)));
}
```

`agentengine describe tuning` shows the numbers of the running game. For what differs from one entity to the next a
component is better: `ghost = { speed = 3 }` in the scene, or in a prefab for all of a kind.

```sh
agentengine run "expect weapon == dagger; set weapon hammer; step 1; shot; expect weapon == hammer"
```
