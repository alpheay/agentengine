# How do I find all enemies, or one entity by its name or tag?

<!-- world: flat -->
<!-- words: distance between two entities, tag, tags, find, FindGameObjectsWithTag, FindObjectOfType, GetComponent, groups, group, get_nodes_in_group, get_node, GetAllActorsOfClass, query, all, nearest, closest, layer, list of enemies -->

A component is the tag. `all::<Coin>()` lists everybody who has it, `each` changes them, and `find` takes the name from
the scene file.

```rust
// In `struct State`:
pub nearest: String,
// In `Ok(Self { .. })` of `new`:
nearest: String::new(),
// In `step`, after the physics:
let player = self.world.find("player").expect("the scene has one"); // By its name.
let here = self.world.get::<Transform2>(player).map(|place| place.position).unwrap_or_default();
// Everybody with a component, and the nearest of them.
let far = |who: Entity| self.world.get::<Transform2>(who).map_or(f64::MAX, |place| place.position.distance_to(here));
let nearest = self.world.all::<Coin>().map(|(who, _)| who).min_by(|a, b| far(*a).total_cmp(&far(*b)));
self.nearest = nearest.map(|who| self.world.label(who)).unwrap_or_default();
// All that have both, to change them. The others keep their colour.
self.world.each::<(&Coin, &mut Shape2)>(|who, (_, shape)| {
    shape.edge = if Some(who) == nearest { Color::WHITE } else { Color::hex(0xd99a1fff) };
});
```

The nearest coin has a white edge. In a script a star finds them: `agentengine state world/*/coin`.

```sh
agentengine run "step 2; expect nearest == coin-6; shot; set world/player/transform2/position [19, 7]; step 1; expect nearest == coin-2"
```
