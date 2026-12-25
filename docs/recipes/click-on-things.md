# How do I click on something in the world, or point at it?

<!-- world: space -->
<!-- words: OnMouseDown, OnMouseOver, OnMouseEnter, input_event, mouse picking, pick, picking, select, selection, highlight, hover object, click object, click on enemy, IPointerClickHandler, outline, ScreenPointToRay, project_ray_origin, GetHitResultUnderCursor, unit selection -->

`input.hit(&self.physics)` is the first collider under the pointer. What the player points at becomes a command like
everything else, and the state knows what is chosen.

```toml
[entities.camera]
rig = { kind = "orbit", target = "stage", distance = 14 }
```

```rust
// In `struct State`:
pub chosen: Option<Entity>,
// In `Ok(Self { .. })` of `new`:
chosen: None,
// In `enum Command`:
Choose(Option<Entity>),
// In `controls`:
if input.pressed("mouse left") {
    // Only what can move, so not the ground and the walls.
    let hit = input.hit(&self.physics).map(|hit| hit.entity);
    send.push(Command::Choose(hit.filter(|who| self.world.has::<Body>(*who))));
}
// In `step`, with the other commands:
Command::Choose(who) => {
    for (who, glow) in [(self.chosen, 0.), (*who, 0.6)] {
        if let Some(material) = who.and_then(|who| self.world.get_mut::<Material>(who)) {
            material.emission = Color::hex(0xffb030ff);
            material.energy = glow;
        }
    }
    self.chosen = *who;
    step.sound("click", ());
}
// In place of `if self.menu || self.is_won()`:
Mouse::Visible
// In `ui`:
if let Some(who) = self.chosen {
    ui.anchor(Anchor::Bottom).id("chosen").panel(|ui| ui.label(self.world.label(who)));
}
```

The crate that was clicked glows, and its name is at the bottom. A click beside everything lets it go.

```sh
agentengine run "step 30; send choose crate-3; step 2; shot; expect world/crate-3/material/energy == 0.6; send choose null; step; expect world/crate-3/material/energy == 0; ui"
```
