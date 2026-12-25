# How do I add a minimap?

<!-- world: flat -->
<!-- words: minimap, mini map, map, radar, overview, RenderTexture, second camera, SubViewport, compass, blip, corner -->

Draw it in `draw`: a small panel, and for each entity a point at its place, made smaller. No second camera is needed.

```rust
// In `impl Game for State`:
fn draw(&self, frame: &mut Frame) {
    let level = Rect2::new(Vec2::ZERO, Vec2::new(43., 12.)); // What the map shows, in units of the world.
    let map = Rect2::new(Vec2::new(frame.size.x - 280., 16.), Vec2::new(264., 74.));
    let to_map = |at: Vec2| {
        let part = (at - level.position) / level.size;
        map.position + Vec2::new(part.x, 1. - part.y) * map.size
    };
    frame.rounded(map.grow(6.), 8., Color::hex(0x101820cc));
    if let Some((level, tiles)) = self.world.first::<Tilemap>() {
        let origin = self.world.get::<Transform2>(level).map(|place| place.position).unwrap_or_default();
        for ([x, y], _) in tiles.layers[0].cells.iter() {
            let corner = to_map(origin + Vec2::new(x as f32, y as f32 + 1.));
            frame.rect(Rect2::new(corner, Vec2::splat(6.2)), Color::hex(0x7f8fa6ff));
        }
    }
    for (coin, _) in self.world.all::<Coin>() {
        frame.circle(to_map(frame.place2(coin).position), 3., Color::hex(0xffd257ff));
    }
    if let Some(player) = self.world.find("player") {
        frame.circle(to_map(frame.place2(player).position), 5., Color::hex(0xe8574aff));
    }
}
```

The red point goes along with the player. In space use `x` and `z` of the places, and `level.size` as large as the
ground. `ui/hud` has a finished one, with the walls of the level and marks for goals.

```sh
agentengine run "hold d; step 60; release d; expect world/player/transform2/position/x > 8; shot"
```
