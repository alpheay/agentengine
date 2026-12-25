# How do I draw a health bar, or a name over somebody's head?

<!-- world: flat -->
<!-- words: health bar, hp bar, hearts, hud, name tag, nameplate, label, world space canvas, WorldToScreenPoint, unproject_position, over head, floating, Slider, ProgressBar, TextureProgressBar, follow, billboard, show the health, health over the enemy, above the head -->

`frame.at(place)` tells where a place of the world is on the screen, and `draw` can put anything there. A bar in a
corner is one line in `ui`.

```toml
[entities.player]
life = { now = 60, most = 100 }
```

```rust
// At the end of `src/state.rs`:
#[derive(Clone, Reflect, Component)]
pub struct Life {
    pub now: f32,
    pub most: f32,
}
// In `types`:
types.add::<Life>();
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    for (who, life) in self.world.all::<Life>() {
        // `frame.place2` is where it is drawn now, between two ticks. In space: frame.place(who).origin + Vec3::UP * 2.
        let Some(at) = frame.at(frame.place2(who).position + Vec2::new(0., 1.)) else { continue };
        let bar = Rect2::new(at - Vec2::new(32., 4.), Vec2::new(64., 8.));
        frame.rounded(bar.grow(2.), 5., Color::hex(0x00000099));
        let part = Rect2::new(bar.position, Vec2::new(64. * life.now / life.most, 8.));
        frame.rounded(part, 4., Color::hex(0x5fce6fff));
        frame.text_centered(&self.world.label(who), at - Vec2::new(0., 30.), 18., Color::WHITE);
    }
}
// In `ui`:
if let Some((_, life)) = self.world.first::<Life>() {
    ui.anchor(Anchor::BottomLeft).width(260).id("life").panel(|ui| ui.progress("Life", life.now / life.most));
}
```

The bar goes along with the player, also in a jump. `feel/numbers` has bars that shrink slowly and harm that jumps off,
for whoever has `health` of `system/health`, and `ui/hud` hearts and bars for the corners.

```sh
agentengine run "step 20; expect world/player/life/now == 60; shot; set world/player/life/now 20; step 1; expect world/player/life/now < 30"
```
