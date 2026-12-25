# How does somebody climb a ladder?

<!-- world: flat -->
<!-- words: ladder, climb, climbing, rope, vine, stairs, ladder movement, is_on_ladder, up and down -->

A ladder is an area without a collider. Whoever is in it and presses up holds on to it: no gravity, and the walk also
goes up and down, until the ground, the end of the ladder or a jump lets go.

```toml
[entities.ladder]
at = [6.5, 4.5]
rungs.size = [0.9, 5]
shape2 = { form.rect = { size = [0.9, 5], corner = 0.05 }, fill = "#8a5a35", layer = 0 }
parts.rung = { at = { line = 12, from = [0, -2.2], to = [0, 2.2] }, shape2 = { form.rect.size = [0.7, 0.12], fill = "#c98d55", layer = 1 } }

[entities.loft]
at = [9, 6.75]
shape2 = { form.rect.size = [4, 0.5], fill = "#8a5a35", layer = 1 }
solid = {}
```

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Rungs {
    pub size: Vec2,
}
// In `types`:
types.add::<Rungs>();
// In `struct State`:
pub climbs: bool,
// In `Ok(Self { .. })` of `new`:
climbs: false,
// In `enum Command`:
/// Up with 1 and down with -1, in this tick.
Climb(f32),
// In `settings`:
settings.bindings.axis("up", ["s/w", "down/up", "pad left y"]);
// In `controls`:
if input.axis("up") != 0. {
    send.push(Command::Climb(input.axis("up")));
}
// In `step`, with the other commands:
Command::Climb(way) => up = *way,
// In place of `let (mut walk, mut jump) = (0., false);`:
let (mut walk, mut jump, mut up) = (0., false, 0.);
// In `step`, before the physics:
if let Some(player) = self.world.find("player") {
    let place = |who: Entity| self.world.get::<Transform2>(who).map_or(Vec2::ZERO, |place| place.position);
    let near = self.world.all::<Rungs>().any(|(it, rungs)| {
        let far = place(player) - place(it);
        far.x.abs() < rungs.size.x * 0.5 && far.y.abs() < rungs.size.y * 0.5 + 0.6
    });
    let character = self.world.get_mut::<Character2>(player).expect("it walks");
    self.climbs = near && (self.climbs || up != 0.) && !(up <= 0. && character.on_ground);
    if self.climbs {
        character.gravity = Some(0.);
        character.velocity = Vec2::new(walk * 2., up * 4.);
    }
}
```

W and S climb, and beside the ladder the player falls again. `move/platformer` has ladders with all of this and a figure
that climbs.

```sh
agentengine run "set world/player/transform2/position [6.5, 2.5]; step 5; hold w; step 60; expect climbs; shot; expect world/player/transform2/position/y > 5; until climbs == false --max 200; release w; hold d; step 40; release d; step 20; expect world/player/transform2/position/y > 7"
```
