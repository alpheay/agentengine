# How do I make beams of light, mist and smoke in the air?

<!-- world: space -->
<!-- words: volumetric, volumetric fog, volumetric lighting, god rays, light shafts, sun shafts, crepuscular, VolumetricFog, FogVolume, Local Volumetric Fog, haze, dust, mist, smoke, atmosphere, spotlight cone, searchlight, headlights -->

`sky.air` is air that one can see: the sun and every lamp make it bright, and behind something it stays dark, which is
what a beam is. An entity with `air` is more of it in one place. Both need nothing else. The shadow of a
lamp is in the air too when it has `shadow = true`. A `tone` keeps the bright parts from ending at white.

```toml
# In place of the old one, all of it:
[entities.sky]
sky = { mood = "dusk", sun = [24, 14], sun_energy = 2, ambient = 0.4, fog = 140, tone = "agx", air = { density = 0.03, lamps = 4 } }

[entities.post]                             # The sun comes through the gaps.
at = { line = 8, from = [-9, 2.5, -4], step = [2.6, 0, 0] }
mesh.box.size = [1.5, 5, 0.4]
material.color = "#8a7462"
solid = {}

[entities.mist]                             # Thin at its sides and above.
at = [7, 0.3, 0]
air = { size = [12, 2.4, 9], density = 0.25 }

[entities.lantern]
at = [-4, 4.6, 1]
transform.rotation = [-90, 0, 0]            # Down.
mesh.ball.radius = 0.15
material = { color = "#ffd9a0", emission = "#ffd9a0", energy = 5 }
light = { color = "#ffc27a", energy = 30, range = 9, spot = 30, shadow = true }
```

After 1 / `density` metres a third of the light is left. Towards the sun beams are bright, and with the sun behind they
are hardly seen: that is `scatter`. What is far away vanishes in `fog` as before, which costs nothing. The air costs about
half a millisecond, and `quality = "low"` half of that.

If entities with `air` only come in play, as smoke does, give the sky `air = { density = 0 }` from the start. Otherwise the
game stops for a second or two at the first one, to make its pipelines. They are seen up to 160 metres from the eye.

```sh
agentengine run "step 30; expect world/sky/sky/air/density == 0.03; shot"
```
