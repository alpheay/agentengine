# How do I make an explosive barrel, or any blast without a shot?

<!-- world: space -->
<!-- words: explosive barrel, exploding barrel, barrel, explode, explosion, blast, AddExplosionForce, OverlapSphere, ApplyRadialDamage, powder keg, gas tank, land mine, mine, bomb, splash damage, area damage, chain reaction -->

First `agentengine add system/shoot`. `blast` beside a `health` goes off when that is down, whoever did it. It hurts and
pushes everybody near it whom no wall hides, loose things fly, and one barrel sets off the next.

```toml
[entities.barrel]                           # barrel-1 and barrel-2
at = [[-2.6, 0.5, -6.4], [-3.6, 0.5, -7.2]]
mesh.cylinder.radius = 0.35
material.color = "#c8402f"
solid = {}
health = { most = 20 }
blast = { radius = 4, harm = 60, push = 8 }  # `agentengine describe blast`: effect, sound, fuse, who is spared.
[entities.player]
health = { most = 100 }
```

```rust
// At the top of `src/state.rs`:
use crate::kit::{health, shoot};
// In `step`, after the physics:
let mut hits = shoot::step(&mut self.world, step, &self.physics);
hits.extend(health::step(&mut self.world));
for hit in &hits {
    // Whom it has thrown back. `feel/hit` does this for whole figures, with a flash and the sound of a blow.
    if let Some(who) = hit.blow.to.and_then(|who| self.world.get_mut::<Character>(who)) {
        who.velocity += hit.blow.push + Vec3::UP * 3.;
    }
}
```

A blast at any place, such as of a mine or a spell, needs no barrel and comes back as hits too:
`shoot::explode(&mut self.world, step, &self.physics, at, &shoot::Blast { radius: 5., ..Default::default() })`.

```sh
agentengine run "set world/player/transform/position [-3, 0, -4]; step 30; set world/barrel-1/health/lost 20; step 2; expect world/barrel-1 gone; expect world/barrel-2/health/lost > 0; expect world/player/health/lost > 10; step 7; shot; expect world/barrel-2 gone; step 30; expect world/crate-1/transform/position/x > -1; expect world/player/transform/position/z > -3"
```
