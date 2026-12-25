# How do I jump up through a platform and stand on it?

<!-- world: flat -->
<!-- words: one way, one-way, platform effector, PlatformEffector2D, jump through, drop through, ledge, cloud, thin platform, semi-solid, go down -->

A collider with `one_way = true` stops only what comes from above. `character.drop = true` lets somebody fall through
the one below their feet.

```toml
[entities.ledge]
at = [[6, 4.6], [6, 7.2]]
shape2 = { form.rect = { size = [4, 0.3], corner = 0.1 }, fill = "#c98a4b", layer = 1 }
collider2 = { shape.box.size = [4, 0.3], one_way = true }
```

```rust
// In `enum Command`:
Drop,
// In `settings`:
settings.bindings.action("drop", ["s", "down", "pad down"]);
// In `controls`:
if input.pressed("drop") {
    send.push(Command::Drop);
}
// In `step`, with the other commands:
Command::Drop => self.world.each::<(&Player, &mut Character2)>(|_, (_, character)| character.drop = true),
```

A jump below the ledge ends on it, and S goes down through it again.

```sh
agentengine run "set world/player/transform2/position [6, 3]; step 30; hold space; step 40; release space; step 40; expect world/player/transform2/position/y > 4.7; shot; press s; step 40; expect world/player/transform2/position/y < 3.5"
```
