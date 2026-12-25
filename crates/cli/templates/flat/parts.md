These components work from a scene file alone, and pictures, sounds and effects have built-in names (`describe assets`):

| | |
| --- | --- |
| `shape2`, `sprite`, `sprite_animation`, `text2`, `tilemap` | what can be seen |
| `solid = {}` | a collider in the form of the shape, or of all tiles with the tag `solid` |
| `body2`, `character2`, `joint2` | what falls and rolls, what walks and jumps, what holds them together |
| `walker` with a goal | seen from above, finds its way around all that is solid, with `step.navigate2` in the code |
| `camera2`, `light2`, `ambient2`, `parallax`, `emitter` | the view, light, the distance, effects |
| `sound`, `sounds`, `music` | one that goes on; those of jumps, landings and hits; music in layers |
