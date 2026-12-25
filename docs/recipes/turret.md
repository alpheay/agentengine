# How does something turn towards its target and shoot at it?

<!-- world: space -->
<!-- words: turret, tower, tower defense, LookAt, look_at, Quaternion.LookRotation, RotateTowards, turn towards, rotate towards, FindLookAtRotation, homing, homing missile, missile, aim at, track target, cannon, sentry gun -->

`Transform::look_at` turns the front, -Z, to a point at once; to turn slowly, go only a part of the way in each tick.
The missile does the same with its own direction, so it can be dodged.

```toml
[entities.turret]
at = [2.5, 0.4, -1]
mesh.box.size = [1, 0.8, 1]
solid = {}
[entities.turret.parts.head]
at = [0, 0.7, 0]
turret = {}
mesh.box.size = [0.7, 0.5, 0.7]
material.color = "#5b6b7f"
parts.barrel = { at = [0, 0, -0.7], mesh.box.size = [0.18, 0.18, 0.9], material.color = "#2e3742" }
```

```toml
# In `assets/prefabs/missile.toml`:
spawned = true
missile = { speed = 7, left = 240 }
mesh.box.size = [0.16, 0.16, 0.5]
material = { color = "#ffb050", emission = "#ff8030", energy = 3 }
emitter = { effect = "fire", scale = 0.4 }
```

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Turret {
    /// Ticks until the next shot.
    #[reflect(default)]
    pub wait: u32,
}
#[derive(Clone, Reflect, Component)]
pub struct Missile {
    pub speed: f64,
    /// Ticks that it still flies.
    pub left: u32,
}
/// A part of the turn that lets it look at a point: 0.1 is a tenth of it in this tick.
fn turn_to(place: &mut Transform, from: Vec3, to: Vec3, part: f64) {
    let wanted = Transform::at(from).look_at(to).rotation;
    place.rotation = place.rotation.slerp(wanted, part).normalized();
}
// In `types`:
types.add::<Turret>().add::<Missile>();
// In `step`, before the physics:
if let Some(player) = self.world.find("player") {
    let target = self.world.global(player).origin + Vec3::UP;
    let heads: Vec<Entity> = self.world.all::<Turret>().map(|(it, _)| it).collect();
    for it in heads {
        let from = self.world.global(it).origin;
        turn_to(self.world.get_mut::<Transform>(it).expect("it stands"), from, target, 0.06);
        let ahead = self.world.get::<Transform>(it).expect("it stands").forward();
        let turret = self.world.get_mut::<Turret>(it).expect("asked above");
        turret.wait = turret.wait.saturating_sub(1);
        if turret.wait == 0 && from.distance_to(target) < 20. && ahead.dot((target - from).normalized()) > 0.98 {
            turret.wait = 90;
            let muzzle = Transform::at(from + ahead * 1.3).look_at(target);
            step.spawn(&mut self.world, "missile", "", muzzle);
            step.sound("shoot", from);
        }
    }
    let mut ends = Vec::new();
    self.world.each::<(&mut Transform, &mut Missile)>(|it, (place, missile)| {
        turn_to(place, place.position, target, 0.04);
        place.position += place.forward() * (missile.speed * step.seconds);
        missile.left = missile.left.saturating_sub(1);
        if missile.left == 0 || place.position.distance_to(target) < 0.6 || place.position.y < 0. {
            ends.push((it, place.position));
        }
    });
    for (it, at) in ends {
        self.world.despawn(it);
        step.effect(&mut self.world, "explosion", at);
        step.sound("explosion", at).volume = 0.5;
        step.shake(&mut self.world, 0.4, at);
    }
}
```

A turret that shoots straight and needs no missile is `gun = { at = { Entity = "player" } }` of `system/shoot`.

```sh
agentengine run "until world/*/missile there --max 200; step 25; shot; expect world/turret.head/turret/wait > 0; until world/*/missile gone --max 400"
```
