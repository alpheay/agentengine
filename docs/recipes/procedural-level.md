# How do I make a level by chance, a new one each time?

<!-- world: flat -->
<!-- words: procedural, procedural generation, generate, generator, random level, roguelike, dungeon generator, PerlinNoise, FastNoiseLite, noise, seed, infinite, endless, chunks, terrain generation -->

Build the tile map in code from the `Random` of the state. The same seed gives the same level, so a player can share it,
and `agentengine run --seed 9` shows another one.

```rust
// In place of `let world = start.load("main")?;`:
let mut world = start.load("main")?;
let mut random = start.random.clone();
let mut tiles = Tilemap::new("blocks");
let (mut height, mut hole) = (2, 0);
for x in 0..200 {
    // A step up or down now and then, and holes that are never wider than a jump.
    height = (height + if random.chance(0.3) { random.whole(-1, 1) as i32 } else { 0 }).clamp(1, 5);
    hole = if hole > 0 { hole - 1 } else if x > 8 && random.chance(0.08) { random.whole(2, 3) } else { 0 };
    if hole == 0 {
        tiles.fill(0, [x, -2, 1, height + 2], "grass");
        if random.chance(0.15) {
            start.spawn(&mut world, "coin", "coin", Vec2::new(x as f32 + 0.5, height as f32 + 0.6))?;
        }
    }
}
if let Some(level) = world.find("level") {
    world.insert(level, tiles);
}
world.each::<&mut Camera2>(|_, camera| camera.limits = None);
```

Another seed is another landscape. An endless one does the same for the next twenty columns whenever the player comes
near. In space `level/plan` makes rooms and corridors with `plan.random = { seed = 7 }`.

```sh
agentengine run "step 60; expect world/player/character2/on_ground; expect world/coin-20 there; shot"
```
