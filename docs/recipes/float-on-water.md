# How does something float on water?

<!-- world: space -->
<!-- words: water, buoyancy, float, floating, boat, ship, ocean, sea, lake, river, waves, raft, WaterBody, sink, swim, buoyant -->

`water` is only to be seen, and `step.water(..)` tells how high its surface is at a place, with the waves. What floats
is a body that is pushed up as much as it is under water, and slowed down there.

```toml
[entities.lake]
at = [0, 0.5, 14]                           # The pool is above the ground here; dig one, or use a terrain.
water = { size = [16, 10], kind = "choppy" }

[entities.raft]
prefab = "crate"
at = [[-2, 1.5, 14], [0, 2, 13], [2, 2.5, 15]]
floats = {}
```

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Floats {}
// In `types`:
types.add::<Floats>();
// In `step`, before the physics:
let floating: Vec<Entity> = self.world.all::<Floats>().map(|(it, _)| it).collect();
for it in floating {
    let at = self.world.global(it).origin;
    let Some(water) = step.water(&self.world, at) else { continue };
    // 0 when it only touches the water, 1 when all of its metre is in it.
    let deep = (water.height - (at.y() - 0.5)).clamp(0., 1.);
    let Some(body) = self.world.get_mut::<Body>(it) else { continue };
    let weight = 9.81 * f64::from(body.mass);
    (body.damping, body.spin_damping) = ((deep * 2.5) as f32, (deep * 3.) as f32);
    // At half of its height it is in balance.
    self.physics.push_at(it, Vec3::UP * (weight * 2. * deep) + water.flow * deep, at + water.normal * 0.4);
}
```

A larger thing gets the push at each of its corners, so that waves tilt it. The finished ships of `vehicle/ships` with
`move/flight` stay above everything. How a figure swims is in the recipe `swimming`.

```sh
agentengine run "send look yaw=180; step 240; shot; expect world/raft-*/transform/position/y > 0.1; expect world/raft-*/transform/position/y < 1.1"
```
