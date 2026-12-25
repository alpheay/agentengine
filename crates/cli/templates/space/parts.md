These components work from a scene file alone, and models, textures, sounds and effects have built-in names (`describe assets`):

| | |
| --- | --- |
| `mesh`, `material`, `light`, `sky`, `emitter`, `trail`, `decal` | what can be seen |
| `camera` and `rig` | it follows somebody: from behind, through the eyes, from above, from the side, around |
| `solid = {}` | a collider in the form of the mesh or model |
| `body`, `character`, `joint` | what falls and rolls, what walks and jumps, what holds them together |
| `walker` with a goal | finds its way around everything solid. `link` is a ladder or door for it, `area` mud or a road |
| `animator` with `graph = "person"` | stands, walks, runs and jumps as its `character` does. `turns`, `attached` |
| `terrain`, `scatter`, `grass`, `on_ground` | hills with forests and meadows: `describe land` |
| `sound`, `sounds`, `music`, `room` | one that goes on; those of steps, jumps and hits; music in layers; an echo |
