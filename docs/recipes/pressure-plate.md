# How does a crate on a plate open a gate?

<!-- world: space -->
<!-- words: pressure plate, button, switch, lever, puzzle, plate, gate, door, trigger, crate, weight, open door, mechanism, floor button, push block -->

First `agentengine add level/doors`. A gate opens with `wish`, and what decides about it is one line in the step:
whether anything that can move stands on the plate.

```toml
[entities.plate]
at = [2.5, 0.04, 4]
mesh.cylinder = { radius = 0.8, height = 0.08 }
material.color = "#c9543f"
plate.gate = "gate"

[entities.gate]
at = [2.5, 1.1, 0.5]
mesh.box.size = [2, 2.2, 0.15]
material.color = "#6b7785"
body.kind = "kinematic"
collider.shape.box.size = [2, 2.2, 0.15]
opens = { shift = [0, -2.1, 0], seconds = 1, sounds = ["gate-open", "gate-close"] }

[entities.weight]
prefab = "crate"
at = [2.5, 0.5, 6.5]
```

```rust
// At the top of `src/state.rs`:
use crate::kit::doors;
use agentengine_game::physics::{Filter, Shape};
// At the end of `src/state.rs`:
/// Opens a gate for as long as something is on it.
#[derive(Clone, Reflect, Component)]
pub struct Plate {
    pub gate: Entity,
}
// In `types`:
types.add::<Plate>();
// In `step`, before the physics:
let plates: Vec<(Entity, Entity)> = self.world.all::<Plate>().map(|(it, plate)| (it, plate.gate)).collect();
for (it, gate) in plates {
    let place = Transform::at(self.world.global(it).origin + Vec3::UP * 0.25);
    let on = self.physics.overlap(&Shape::Ball { radius: 0.5 }, &place, &Filter::all());
    let pressed = on.iter().any(|who| self.world.has::<Body>(*who) || self.world.has::<Character>(*who));
    self.world.get_mut::<doors::Opens>(gate).expect("the scene gives it").wish = pressed;
    self.world.get_mut::<Material>(it).expect("it is drawn").color = Color::hex(if pressed { 0x6fcf5fff } else { 0xc9543fff });
}
doors::step(&mut self.world, step, &self.physics);
```

Whoever stands on the plate opens the gate, and it closes behind him; a crate that is pushed there holds it open. In a
flat game the gate is moved as in the recipe `tween`.

```sh
agentengine run "step 30; expect world/gate/opens/open == 0; set world/weight/transform/position [2.5, 0.6, 4]; step 90; shot; expect world/gate/opens/open > 0.9; set world/weight/transform/position [6, 0.5, 6]; step 120; expect world/gate/opens/open == 0"
```
