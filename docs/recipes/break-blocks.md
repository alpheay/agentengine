# How do I dig or break walls of tiles?

<!-- world: flat -->
<!-- words: destructible, destroy, break, dig, mine, block, blocks, tiles, SetTile, set_cell, terrain destruction, wall, brick, minecraft, terraria, bomb, dynamic tilemap -->

A tile map is a component like any other: `clear` takes a cell away and `set` puts one there. The collider of `solid`
follows by itself.

```rust
// In `enum Command`:
Dig(Vec2),
// In `settings`:
settings.bindings.action("dig", ["mouse left"]);
// In `controls`:
if input.pressed("dig") {
    send.push(Command::Dig(input.pointer2()));
}
// In `step`, with the other commands:
Command::Dig(at) => {
    if let Some(level) = self.world.find("level") {
        let corner = self.world.get::<Transform2>(level).map(|place| place.position).unwrap_or_default();
        let tiles = self.world.get_mut::<Tilemap>(level).expect("the level has tiles");
        let cell = tiles.cell_at(*at - corner);
        if tiles.get(0, cell).is_some() {
            tiles.clear(0, cell);
            step.effect(&mut self.world, "dust", *at);
            step.sound("thud", *at);
        }
    }
}
```

A click takes a tile away, and whoever stood on it falls. A wall of its own entity is simpler still:
`self.world.despawn(wall)` and a few crates in its place.

```sh
agentengine run "step 20; send dig {x:3.5,y:1.5}; send dig {x:3.5,y:0.5}; step 12; expect world/player/transform2/position/y < 2; shot"
```
