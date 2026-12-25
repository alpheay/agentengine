# How do I make a prefab, place it many times and spawn it?

<!-- world: flat -->
<!-- words: prefab, Instantiate, instance, instantiate, PackedScene, blueprint, spawn, SpawnActor, template, copy, clone, variant, reusable, nested prefab, scene inheritance -->

A prefab is a file in `assets/prefabs` with the lines of one entity. A scene names it, changes what differs, and a list
of places makes copies.

```toml
# In `assets/prefabs/mushroom.toml`:
shape2 = { form.rect = { size = [0.4, 0.7], corner = 0.1 }, fill = "#f3e6d0", layer = 1 }
[parts.cap]
at = [0, 0.4]
shape2 = { form.capsule = { radius = 0.25, height = 0.5 }, fill = "#d8404a", layer = 2 }
transform2.degrees = 90
# In `assets/scenes/main.toml`:
[entities.mushroom]                         # mushroom-1 to mushroom-3
prefab = "mushroom"
at = [[5.5, 2.35], [6.5, 2.35], [9.5, 2.35]]
[entities.old]                              # Everything of the prefab, and one thing different.
prefab = "mushroom"
at = [12, 2.35]
parts.cap.shape2.fill = "#8a6fd1"
```

```rust
// In `step`, after the physics:
if step.tick.0 == 60 {
    // The file, a name for it or "", and what is different: a place, or anything that a scene could say.
    let changes = json!({"at": [7.5, 3], "transform2": {"scale": [2, 2]}});
    step.spawn(&mut self.world, "mushroom", "giant", changes);
}
```

Four mushrooms stand there, one of them with a violet cap, and after a second a giant. A change of the file changes all
of them while the game runs. `extends = "mushroom"` at the top of another prefab makes a variant.

```sh
agentengine run "expect world/mushroom-3 there; step 61; expect world/giant/transform2/scale/x == 2; expect world/giant.cap/shape2 there; shot"
```
