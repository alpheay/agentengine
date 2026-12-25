# How do I aim or build with the mouse?

<!-- world: flat -->
<!-- words: mouse, aim, pointer, cursor, ScreenToWorldPoint, get_global_mouse_position, look at mouse, click, place, screen to world, world position, turn towards, crosshair, build, drag, object follows the mouse, follow the mouse, mouse position -->

`input.pointer2()` is the place of the mouse in a flat world. Only `controls` knows it, so send it with the command:
then a replay and a test aim at the same place.

```toml
[entities.cannon]
at = [8, 3.4]
shape2 = { form.rect = { size = [1.6, 0.5], corner = 0.1 }, fill = "#39424e", layer = 2 }
```

```rust
// In `enum Command`:
Aim(Vec2),
Build(Vec2),
// In `settings`:
settings.bindings.action("build", ["mouse left"]);
// In `controls`:
send.push(Command::Aim(input.pointer2()));
if input.pressed("build") {
    send.push(Command::Build(input.pointer2()));
}
// In `step`, with the other commands:
Command::Aim(at) => {
    if let Some(place) = self.world.find("cannon").and_then(|who| self.world.get_mut::<Transform2>(who)) {
        place.degrees = (*at - place.position).angle().to_degrees() as f32;
    }
}
Command::Build(at) => {
    step.spawn(&mut self.world, "crate", "built", *at);
}
```

The cannon turns to the mouse, and a click drops a crate there. In space it is `input.ground(0.)` for a place on the
ground and `input.hit(&self.physics)` for what is below the pointer.

```sh
agentengine run "input pointer 800 200; step 2; expect world/cannon/transform2/degrees > 10; press mouse left; step 1; expect world/built there; step 20; shot"
```
