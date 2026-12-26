# How do several agents build one scene at the same time?

<!-- world: space -->
<!-- words: split, split up, big scene, several files, include, team, teamwork, together, parallel, merge conflict, additive scene, LoadSceneMode, multi scene, sub-scene, SubScene, nested scene, instanced scene, sublevel, World Partition, one file per actor, lighting scene -->

Give everybody a file, and let one short scene include them all. `town/props/*` takes each file of that folder, in the
order of the names. So whoever adds something writes a new file, and nobody touches one that another one works on.

```toml
# In `assets/scenes/town.toml`:
include = ["town/base", "town/lighting", "town/cameras", "town/props/*"]   # Finished: nobody has to change this again.

# In `assets/scenes/town/base.toml`:
[entities.ground]
at = [0, -0.5, 0]
mesh.box.size = [120, 1, 120]
material = { color = "#b9a888", texture = "grid", tile = 4 }
solid = {}
[entities.player]
at = [0, 0, 8]
character = {}
animator = { model = "mannequin", graph = "person" }
turns = {}
player = { speed = 4.5, jump = 1.25 }

# In `assets/scenes/town/lighting.toml`:
[entities.sky]
sky = { mood = "day", sun = [24, 215], sun_color = "#ffd9a0", fog = 120, occlusion = 1 }

# In `assets/scenes/town/cameras.toml`:
needs = ["player"]                          # It is in another file.
[entities.camera]
camera = { fov = 60 }
rig = { kind = "behind", target = "player", distance = 5 }

# In `assets/scenes/town/props/market.toml`:
[entities.market-stall]
at = [[-3, 0.5, 0], [0, 0.5, -1], [3, 0.5, 0]]
mesh.box.size = [2, 1, 1]
material.color = "#c2703d"
solid = {}
[entities.market-crate]
prefab = "crate"
at = [[-4.6, 0.5, 0.2], [1.5, 0.5, -1.2]]

# In `assets/scenes/town/props/well.toml`:
[entities.well]
at = [-1.5, 0.45, 4]
mesh.cylinder = { radius = 0.9, height = 0.9 }
material.color = "#8d99a6"
solid = {}
```

- Say who has which file, and let names begin with that of the file, such as `market-stall`. If two files make the same
  entity, `agentengine check` names both.
- To speak of an entity of another file write `needs`. To change one, write `include = ["town/base"]` and then
  `[entities.player]` with the lines that differ. Every file is there only once, however often it is included.
- A running game takes a new file over with its next step, and removes what came from a file that is gone. The rest goes
  on. While any file has a mistake everything stays as it was, and `agentengine log` tells which file and line.
- A `*` is any text without a `/`: the folders inside of `props` are `town/props/*/*`.

```sh
agentengine run --scene town "step 30; expect world/market-stall-3 there; expect world/well there; expect world/player/character/on_ground == true; shot; hold w; step 60; expect world/player/transform/position/z < 6"
```
