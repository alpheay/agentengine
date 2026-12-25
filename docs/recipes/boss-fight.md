# How do I make a boss fight in space, with attacks that one sees coming?

<!-- world: space -->
<!-- words: boss, boss fight, boss battle, telegraph, warning area, marked ground, area of effect, AoE, raid boss, phases, slam, charge, leap, enrage, summon, boss health bar, Souls boss, dark souls -->

First `agentengine add system/boss foe/undead character/knight feel/hit`. What a boss does is a file: phases that begin
as its health goes down, and attacks whose places are painted on the ground before they come.

```toml
# In `assets/bosses/chief.toml`:
name = "The Old Guard"
[[phases]]
until = 0.5                                 # Until half of its health is left.
attacks = ["sweep", "leap"]
rest = [1.5, 2.5]                           # Seconds between two. Meanwhile it fights as its `enemy` says.
[[phases]]
says = "Enough!"
speed = 1.2                                 # All warnings are shorter.
attacks = ["leap", "sweep", "leap"]
rest = [1, 2]
[attacks.sweep]
warns = 0.9                                 # Seconds from the first sign to the blow.
moves = ["heavy", "strike"]                 # The first of these movements that its figure has.
far = [0, 5]                                # Only if somebody is so near.
areas = [{ shape.cone = { radius = 4, angle = 160 }, harm = 20, push = 8, sound = "swing-heavy", effect = "" }]
[attacks.leap]
warns = 1.1
moves = ["strike_3", "heavy"]
far = [3, 14]
areas = [
    { shape.circle.radius = 2.6, at = "foe", goes = true, harm = 24, sound = "thud-stone", shake = 0.6 },
    { shape.ring = { inner = 2.6, radius = 5 }, after = 0.6, harm = 14, effect = "boss-wave", sound = "rumble" },
]
```

```toml
# In place of the old one, all of it:
[entities.player]
prefab = "knight"
at = [0, 0, 6]
player = { speed = 4, jump = 1 }
health = { most = 100, team = "us", mercy = 20 }
fighter = { player = true, harm = 14 }
guard = {}

[entities.chief]
prefab = "foes/skeleton-warrior"
at = [1, 0, -4]
transform.rotation = [0, 180, 0]
build = { height = 1.5, width = 1.2 }
health = { most = 200, poise = 40 }         # With `poise` small blows do not stop it.
boss = { file = "chief" }
```

```rust
// At the top of `src/state.rs`:
use crate::kit::fight::{self, Wish};
use crate::kit::{boss, enemy, health, hit, shoot};
// In `settings`:
Wish::keys(&mut settings.bindings);
// In `enum Command`:
Fight(Wish),
// In `controls`:
send.extend(Wish::read(&self.world, input).map(Command::Fight));
// In `step`, with the other commands:
Command::Fight(wish) => wish.give(&mut self.world),
// In `step`, before the physics:
let news = boss::step(&mut self.world, step, &self.physics);
let told = enemy::step(&mut self.world, step, &self.physics);
// In `step`, after the physics:
if news.has(&boss::What::Falls) {
    step.stinger("won");
}
let mut hits = fight::step(&mut self.world, step, &self.physics);
hits.extend(shoot::step(&mut self.world, step, &self.physics));
hits.extend(health::step(&mut self.world));
enemy::show(&mut self.world, step, &told);
hits.extend(told.hits);
hits.extend(news.hits);
hit::show(&mut self.world, step, &hits);
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    enemy::draw(&self.world, frame);
    boss::draw(&self.world, frame); // Its name and its health.
}
```

`agentengine describe bosses` has the rest: lines, shots, helpers. `foe/bone-king` is a finished one with three phases
and seven attacks, and needs only `prefab = "foes/bone-king"` and these lines.

```sh
agentengine run "until world/chief/boss/now/doing == attacks --max 1200; step 30; shot; until world/player/health/lost > 0 --max 1200; set world/chief/health/lost 120; until world/chief/boss/now/phase == 1 --max 600; set world/chief/health/lost 200; until world/chief/boss/now/doing == down --max 60"
```
