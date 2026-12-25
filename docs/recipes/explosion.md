# How do I make an explosion that throws things away?

<!-- world: flat -->
<!-- words: explosion, explode, bomb, AddExplosionForce, blast, grenade, radius damage, impulse, knockback, shockwave, push away, area damage -->

`self.physics.explode(place, radius, impulse)` pushes every body near it, `overlap` tells who stands in the circle, and
one line each makes fire, noise and shaking.

```toml
[entities.bomb]
prefab = "crate"
at = [22.6, 3]
shape2 = { form.rect = { size = [1, 1], corner = 0.5 }, fill = "#2b2b33", edge = "#e8574a" }
fuse = { left = 60 }
```

```rust
// At the top of `src/state.rs`:
use agentengine_game::physics::{Filter2, Shape2 as Around};
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Fuse {
    pub left: u32,
}
// In `types`:
types.add::<Fuse>();
// In `step`, before the physics:
let mut due = Vec::new();
self.world.each::<(&Transform2, &mut Fuse)>(|bomb, (place, fuse)| {
    fuse.left = fuse.left.saturating_sub(1);
    due.extend((fuse.left == 0).then_some((bomb, *place)));
});
for (bomb, place) in due {
    let at = place.position;
    self.world.despawn(bomb);
    self.physics.explode(at, 5., 9.);
    for who in self.physics.overlap(&Around::Ball { radius: 5. }, &place, &Filter2::all()) {
        step.log(json!({"in the blast": self.world.label(who)})); // Here it would lose health.
        if let Some(place) = self.world.get::<Transform2>(who).cloned()
            && let Some(character) = self.world.get_mut::<Character2>(who)
        {
            character.velocity = at.direction_to(place.position) * 12. + Vec2::new(0., 6.); // No body: throw it by hand.
        }
    }
    step.effect(&mut self.world, "explosion", at);
    step.sound("explosion", at);
    step.shake(&mut self.world, 0.8, at);
}
```

After a second the crates fly apart. Whoever flies up lands with a sound, because `sounds = {}` hears it.
In space `explosive-barrel` is shorter: it hurts too, and stops at walls.

```sh
agentengine run "set world/player/transform2/position [21.5, 3]; step 40; let y = world/crate-1/transform2/position/y; step 26; shot; expect world/bomb gone; expect world/crate-1/transform2/position/x > 24.6"
```
