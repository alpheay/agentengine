# How do I make a car that drives well?

<!-- world: space -->
<!-- words: car, vehicle, drive, driving, WheelCollider, VehicleBody3D, ChaosVehicle, wheels, racing, race, drift, kart, truck, steering, handbrake, engine sound, suspension -->

First `agentengine add move/car vehicle/cars camera/behind`. The car of the piece has no wheels that a simulation would
roll: it holds the road, leans and drifts by rules that are fun at once, and its numbers stand beside `car`.

```toml
# In place of the old one, all of it:
[entities.player]
prefab = "car/racer"
at = [1, 0, 10]
car = { player = true }

# In place of the old one, all of it:
[entities.camera]
prefab = "car-camera"
rig.target = "player"
```

```rust
// At the top of `src/state.rs`:
use crate::kit::car;
// In `enum Command`:
Drive(car::Wish),
// In `settings`:
car::keys(&mut settings.bindings);
// In `controls`:
send.extend(car::Wish::read(&self.world, input).map(Command::Drive));
// In `step`, with the other commands:
Command::Drive(wish) => wish.give(&mut self.world),
// In `step`, before the physics:
for event in car::step(&mut self.world, step, &self.physics) {
    if let car::Event::Bumped { speed, .. } = event {
        step.shake(&mut self.world, (speed * 0.05).min(0.6), ());
    }
}
// In `ui`:
if let Some((_, car)) = self.world.first::<car::Car>() {
    ui.anchor(Anchor::BottomRight).id("speed").panel(|ui| ui.heading(format!("{:.0} km/h", car.kmh())));
}
```

W and S, A and D, and Space for the handbrake. `move/driver` lets the computer drive and counts laps, `sound/engines`
has engines.

```sh
agentengine run "step 10; hold w; step 75; hold a; step 25; shot; expect world/player/transform/position/z < 0; release w; release d"
```
