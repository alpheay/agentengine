# How do I shoot bullets that hit something?

<!-- world: flat -->
<!-- words: bullet hits enemy, collision, collide, detect a hit, bullet, projectile, shoot, fire, gun, shot, laser, missile, hit, shooter, Rigidbody.AddForce, move_and_collide, cooldown, arrow, throw, weapon, swap weapons, shotgun spread -->

A bullet is a prefab with a small component: its velocity and how long it lives. In each tick a ray looks along the way
of this tick, so that not even a fast one goes through a wall.

```toml
# In `assets/prefabs/bullet.toml`:
spawned = true                              # Only the code uses it.
shape2 = { form.circle.radius = 0.12, fill = "#fff2a8", edge = "#e8574a", edge_width = 0.05, layer = 3 }
bullet = { velocity = [24, 0], left = 90 }
```

```rust
// At the top of `src/state.rs`:
use agentengine_game::physics::Filter2;
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Bullet {
    pub velocity: Vec2,
    /// Ticks until it is gone.
    pub left: u32,
}
// In `types`:
types.add::<Bullet>();
// In `enum Command`:
Shoot,
// In `settings`:
settings.bindings.action("shoot", ["x", "mouse left", "pad west"]);
// In `controls`:
if input.pressed("shoot") {
    send.push(Command::Shoot);
}
// In `step`, with the other commands:
Command::Shoot => {
    let place = self.world.find("player").and_then(|who| self.world.get::<Transform2>(who)).cloned();
    if let Some(place) = place {
        step.spawn(&mut self.world, "bullet", "", place.position + Vec2::new(0.6, 0.));
        step.sound("shoot", place.position);
    }
}
// In `step`, after the physics:
let mut gone = Vec::new();
self.world.each::<(&mut Transform2, &mut Bullet)>(|who, (place, bullet)| {
    let way = bullet.velocity * step.seconds;
    let hit = self.physics.ray(place.position, way, way.length() as f32, &Filter2::all());
    place.position += way;
    bullet.left = bullet.left.saturating_sub(1);
    if hit.is_some() || bullet.left == 0 {
        gone.push((who, bullet.velocity, hit));
    }
});
for (bullet, velocity, hit) in gone {
    self.world.despawn(bullet);
    let Some(hit) = hit else { continue };
    self.physics.hit_at(hit.entity, velocity * 0.1, hit.point); // Kilograms times units per second.
    step.effect(&mut self.world, "sparks", hit.point);
    step.log(json!({"hit": self.world.label(hit.entity)})); // Here it would lose health.
}
```

X or the left button shoots to the right, and the crates jump when they are hit. In space `system/shoot` has guns,
magazines, grenades and a crosshair.

```sh
agentengine run 'set world/player/transform2/position [21.5, 3]; step 20; let x = world/crate-1/transform2/position/x; press x; step 4; shot; step 30; expect world/crate-1/transform2/position/x > $x; expect world/*/bullet gone'
```
