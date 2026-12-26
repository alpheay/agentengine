# How do rooms get dark, and light goes from wall to wall?

<!-- world: space -->
<!-- words: global illumination, GI, indirect light, bounce light, baked lighting, lightmap, Lightmapper, light probe, LightProbeGroup, Adaptive Probe Volumes, LightmapGI, VoxelGI, SDFGI, Lumen, ambient too bright indoors, dark room, interior, cellar, color bleeding -->

`sky.ambient` is as bright in a cellar as in a field. `probes` takes its place in a box around a house or a yard: what
is lit there throws light on the rest, and where nothing comes in it is dark. It is worked out when the scene is first
drawn, in less than a second, and kept for the next start.

```toml
[entities.light]                            # The middle of a box that ends in the outer walls.
at = [-20, 1.5, 0]
probes = { size = [12.4, 3.4, 6.4], spacing = 1 }

[entities.front]                            # And the back.
at = [[-20, 1.5, 3.1], [-20, 1.5, -3.1]]
mesh.box.size = [12.4, 3, 0.2]
material.color = "#e8e2d4"
solid = {}

[entities.end]
at = [[-26.1, 1.5, 0], [-13.9, 1.5, 0]]
mesh.box.size = [0.2, 3, 6]
material.color = "#b03a2e"                  # The white walls beside it get some of that.
solid = {}

[entities.between]                          # With a door of 2 metres.
at = [[-20, 1.5, -2], [-20, 1.5, 2]]
mesh.box.size = [0.2, 3, 2]
material.color = "#e8e2d4"
solid = {}

[entities.roof]
at = [-20, 3.1, 0]
mesh.box.size = [12.6, 0.2, 6.4]
material.color = "#e8e2d4"
solid = {}

[entities.lamp]                             # Only in the left room.
at = [-23, 2.6, 0]
light = { color = "#ffd9a0", energy = 8, range = 9, shadow = true }
```

- A lamp that flickers or goes out is right in the same picture. A door that the code turns gets `movable = {}`: it takes
  the light, and the walls do not ask where it is.
- A thin wall holds the light back. A room needs a point of the grid in it, better three along each side.
- Hang a lamp further from walls and roofs than a 64th of its `range`, or its light goes through them.
- Too dark? `shot --overlay probes` shows each point in its light, and red those within a wall. Give the lamps more
  `energy`, or the sky a `tone`, which keeps the bright side from ending at white.

`agentengine describe probes` tells what costs a new calculation and what does not.

```sh
agentengine run "step 5; expect world/light/probes/spacing == 1; shot --eye -14.6,1.7,2.4 --target -23,1.2,-1"
```
