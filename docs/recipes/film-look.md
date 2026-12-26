# How does a picture look like film?

<!-- world: space -->
<!-- words: bloom, post processing, post-processing, PostProcessVolume, PostProcessing, Volume, WorldEnvironment, Environment, color grading, colour grading, color correction, LUT, cube, lookup table, film grain, halation, tone mapping, tonemapping, ACES, AgX, HDR, glow around lights, lens, cinematic, filter -->

All of it belongs to the `sky` of the scene. `tone` lets light go on above white, and only then the others do something:
`bloom` spreads it in the lens, `halation` is the red ring of film around lamps, `grain` its grain.

```toml
# In place of the old one, all of it:
[entities.sky]
sky = { mood = "dusk", tone = "agx", saturation = 1.25, contrast = 1.15, bloom = 0.3, halation = 0.5, grain = 0.15, lut = "evening" }

[entities.bulb]
at = [1.6, 2, 0.5]
mesh.ball.radius = 0.12
material = { color = "#fff0d0", emission = "#ffd9a0", energy = 16 }     # 4 is a sign, 16 a bulb.
light = { color = "#ffd9a0", energy = 3, range = 7 }
```

`lut` names a table of colors, the look that a grading program exports as a 3D `.cube`. It takes finished colors in sRGB,
and one for ACES, which brings its own curve, takes `tone = "log"`. This one has only the eight corners, red first: black
turns a little blue, and white a little warm.

```text
# In `assets/looks/evening.cube`:
LUT_3D_SIZE 2
0.01 0.02 0.06
1 0.02 0.05
0.01 0.97 0.06
1 0.97 0.05
0.01 0.02 0.95
1 0.02 0.93
0.01 0.96 0.95
1 0.97 0.9
```

`agentengine describe Sky` has all fields, and they change while the game runs:

```sh
agentengine run "set world/sky/sky/bloom 1; step 1; expect world/sky/sky/bloom == 1; shot"
```

For one picture to show, `shot --fine 16 --size 3840x2160` has no steps at any edge.
