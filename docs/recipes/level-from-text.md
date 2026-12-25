# How do I draw a level as text?

<!-- world: flat -->
<!-- words: level, text file, ascii, map, tiles, tilemap, tile map, TileMap, letters, grid, level editor, legend, rows, csv, tiled, build a level -->

Draw it with letters in the scene, one for each cell. `cells.rows` turns letters into tiles, and `at = { letter = "o" }`
puts an entity wherever that letter stands.

```toml
# In `assets/scenes/tower.toml`:
[values]
plan = """
s............s
s....o..o....s
s...gggggg...s
s.........o..s
s.P......ggg.s
gggg..ggggggsg
"""
[entities.camera]
at = [7, 3]
camera2 = { height = 7, background = "#f0c987" }
[entities.level]
at = [0, 0]
solid = {}
tilemap.sets = ["blocks"]
tilemap.layers = [{ cells = { rows = "$plan", legend = { g = "grass", s = "stone", P = ".", o = "." } } }]
[entities.player]
at = { letter = "P", rows = "$plan" }
character2 = {}
shape2 = { form.capsule = { radius = 0.36, height = 0.96 }, fill = "#e8574a" }
solid = {}
player = { speed = 7, jump = 3.3 }
[entities.coin]
prefab = "coin"
at = { letter = "o", rows = "$plan" }
```

`agentengine describe assets` names the tiles that are there without a file. In space `level/plan` builds walls, doors
and floors from such a text.

```sh
agentengine run --scene tower "step 30; expect world/player/character2/on_ground; expect world/coin-3 there; expect world/coin-4 gone; shot"
```
