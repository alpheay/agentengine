# Skies, materials, wind and water

`describe sky`, `material`, `sway` and `water` have all fields. A running game takes over every change of them and of
the pictures. What a scene does not ask for costs nothing. `agentengine kits light` and `agentengine kits material` have
finished ones: `prefab = "light-day"` is a whole sky with its light, and `material = "grass"` a meadow.

## A picture as the sky

```toml
[entities.sky]
sky = { picture = "skies/day.jpg", turn = 30, fog = 120 }
```

The picture shows everything around (equirectangular), with 4096 x 2048 or 2048 x 1024 texels. North (-Z) is in its
middle, and `turn` moves it to the right. All else is measured in it when it is loaded, in 3 ms: where the sun stands,
its color and strength, the light from all sides, the haze at the horizon, and what metal and water mirror.

- `sun`, `sun_energy`, `sun_color`, `ambient`, `ambient_color`, `color`, `strength` and `exposure` correct that.
  A sun behind clouds is weak and shines from their brightest place.
- `haze = 0` keeps the ground of a picture that has one, such as a forest or a room. Without it and with `fog`, the
  lower half becomes the haze of the horizon, so that the ground ends softly.
- `next = "skies/sunset.jpg"` and `blend` from 0 to 1 let the evening come. Light, haze and mirrors go with it.
- `mood` still chooses what is not said, such as contrast and glow. Without `picture` a sky is painted as before.
- `contrast`, `saturation`, `vignette`, `tint_dark` and `tint_bright` change the finished picture. A pale blue in the
  dark places and a pale orange in the bright ones make an evening.
- `tone = "agx"` or `"neutral"` lets light go on above white and shows it with a curve, see below.
- `Sky::between(&day, &night, by)` is a whole sky on the way from one to another. The sun goes out before the moon comes
  up. With `kits/light/clock` a day goes by itself.

Pictures in `assets/skies` are compressed by themselves: 11 MB on the card instead of 45 MB for 4096 x 2048.

## Light above white

```toml
sky = { mood = "dusk", tone = "agx", saturation = 1.25, contrast = 1.15 }
```

Without a `tone` each surface ends at white: a red lamp with an `energy` of 16 is orange, a blue one cyan. With one the
scene is lit first and shown then, so that strong light turns white and keeps its hue. It works with every mood and
picture, in the running game too: `set world/sky/sky/tone neutral`. The first picture after that makes its pipelines.

- `"neutral"` keeps clear colors as they are written. A scene that is tuned already looks almost the same, so begin here.
- `"agx"` is film, for sun, fire, neon and night. It takes a fifth of the color away, which the line above brings back.
- An `exposure` that is there already has to be doubled, because it counts in light now.
- `energy` of an `emission`: 1 is paint in the sun, 4 a sign, 16 a bulb. With `"agx"` let them be as strong as that. With
  `"neutral"` a sign over 2 turns pale. A white one glows from 1.2 on and fully from 2, where 1 is enough without a tone.
- A `picture` of a sky ends at white. With `"agx"` its sun is 201 of 255, a grey, so take `"neutral"` for a bright day.

[Tone](../render/Tone.md) has numbers, and what a shader of your own needs.

### Lens and film

```toml
sky = { mood = "night", tone = "agx", bloom = 0.3, halation = 0.5, grain = 0.15, lut = "looks/evening.cube" }
```

All four need a `tone` and do nothing without it, which `check` tells. They take the place of nothing but `glow` and
`halo`, which rest while `bloom` or `halation` is above 0: light spreads only once.

- `bloom` spreads light around whatever is bright, the further the brighter it is. The picture as a whole stays as bright,
  so dark places beside a lamp get lighter and the lamp itself a little darker. 0.3 is a good lens at night. By day 0.1 is
  enough, for all of a bright picture gets softer with it.
- `halation` is the red ring that film has around lamps, `grain` its grain.
- `lut` is a look from a grading program, a 3D `.cube` below `assets`. It takes and gives sRGB. Change the file and the
  running game has it. One with a curve of its own, such as ACES, needs `tone = "log"`. A mistake in the file is told
  with its line.

[Bloom](../render/Bloom.md) has the numbers. For one picture to show, `shot --fine 16 --size 3840x2160` takes the mean of
16 pictures of the same moment, so that no edge has steps.

### What the lens is sharp at

```toml
[entities.camera]
camera = { lens = 85, focus = "player", aperture = 1.4 }
```

`focus` is an entity, wherever it goes, or metres along the view. The rest gets blurred, and lamps become discs. A small
`aperture` and a long `lens` blur much: 85 and 1.4 is a face before a street at night, 50 and 2.8 a scene of a film, and
a `lens` of 24 is sharp nearly everywhere unless something is very close. `aperture = 16` is almost off.

- It is sharp at the middle of somebody as the camera sees it, not at their back. The same state gives the same picture,
  so a change of `focus` is a cut. For a slow one a game moves metres in its `step`: `camera.focus = Some(Focus::At(4.))`.
- All is sharp while the entity is not in front of the camera: behind it, around it, or not drawn because its `rig` is too
  near, as with `kind = "eyes"` or before a wall.
- Lamps that shall be discs need a `tone` in the `sky`, or they were cut off at white before.
- Text and the interface stay sharp, and so do `inspect`, `drawn` and the overviews.

[Focus](../render/Focus.md) says how fire, smoke and glass are blurred, and what it costs.

## Air that one can see

```toml
[entities.sky]
sky = { mood = "dusk", tone = "agx", air = { density = 0.03, scatter = 0.6 } }

[entities.mist]
at = [7, 0.3, 0]
air = { size = [12, 2.4, 9], density = 0.25 }
```

The sun and the lamps make it bright, and in their shadows it stays dark: beams through a window, between trees, around
a street lamp. A lamp needs `shadow = true` for that. `fog` hides what is far away and costs nothing, and a game can have
both. The overviews of a scene have neither, so that one sees something. [Air](../render/Air.md) has numbers.

The first picture with air makes its pipelines, which can stop a game for a second or two. Where smoke or mist only comes
in play, give the sky `air = { density = 0 }` from the start. An entity in the scene with a density of 0 does the same.

## Materials

```toml
[entities.floor]
mesh.box.size = [20, 1, 20]

[entities.floor.material]
color = "#ffffff"                       # Multiplied with the picture.
texture = "materials/stone/color.webp"
normal = "materials/stone/normal.webp"  # Green is up.
orm = "materials/stone/orm.webp"        # Occlusion in red, roughness in green, metal in blue.
height = "materials/stone/height.webp"  # Only for `over` and `wet`.
tile = 2.4                              # Metres that one picture covers.
mapping = "world"                       # The same scale on boxes of any size.
vary = "tone"
wet = 0.5
over = { by = "low", color = "#4c5a32", amount = 0.3 }
```

- With `orm`, a `roughness` of 0.6 (the default) takes the picture as it is, and 0.3 halves it. `metallic` is the least
  metal.
- `mapping`: `mesh` is the UV of the mesh, `world` is for what stands still, `own` for what moves and for balls.
- `vary`: `tone` has lighter and darker places. `turn` also turns copies of the pictures, for grass, sand and gravel. It
  is wrong for laid stones and boards.
- `over` is a second layer: `up` for snow, moss and dust on top, `low` for what lies in the joints, `patches`, `paint`
  where the mesh is painted red, `mask` where a picture is white.
- `wet` makes it dark and smooth. From about 0.4 on there are puddles on level ground.
- `flow = [0, 0.5]` moves the pictures. `emission_texture` says where it shines, together with `energy`.
- `cut = 0.5` has holes where the alpha of `texture` is lower: leaves, grass, fences.
- `finish = "tinted"` is colored glass with bumps that bends what is behind it: `color = "#46b8ff66"`, `bend = 0.6`.

### With a name

A material in a file of its own is one word in a scene, for a second layer, and for the ground of a `terrain_look`:

```toml
# assets/materials/oak.toml
texture = "textures/oak/color.webp"
normal = "textures/oak/normal.jpg"
tile = 1.6
mapping = "world"
```

```toml
material = "oak"
material = { like = "oak", color = "#c9a27e", wet = 0.3 }   # The same with a change.
material = { like = "gravel", over = { like = "snow", by = "up", amount = 0.7 } }
terrain_look = { ground = "meadow", path = "dirt", cliff = "rock" }
```

In code it is `Material::like("oak")`. The component keeps the name, and the file is read when it is drawn, so a change
of the file is seen everywhere. `describe materials` lists them, and `sheet material:oak` shows one on a ball, a box, a
floor and a wall.

A folder of materials brings its own `assets.toml`, so that the card needs a quarter of the memory:

```toml
[[texture]]
files = ["*/color.webp", "*/orm.webp", "*/height.webp"]
compress = "color"
[[texture]]
files = ["*/normal.webp"]
compress = "normal"
```

## Wind

`sway = { amount = 0.3 }` bends the mesh of its entity, more towards its top, with gusts that cross the world. It takes
shapes and models, also those whose leaves are holes in a picture, but no figures with bones and no glass.
`paint = true` takes the red paint of the mesh instead of the height. Colliders stay where they are.

## Water

```toml
[entities.pond]
at = [0, -0.4, 0]
water = { size = [40, 30], round = true, kind = "calm" }
```

`calm`, `stream` or `choppy` choose waves and ripples, `waves` their height in metres. `flow = [1.2, 90]` lets it run to
the east. `color` is deep water, `shallow` is near the ground, `clear` how far one sees into it, `foam` up to which
depth it foams at the shore. `mirror = true` also mirrors what stands beside it. It always lies level.

`step.water(&self.world, place)` gives the height, the normal and the flow there, with the waves of the picture. What
floats takes its height from that.

## What it costs

Apple M5 Pro, milliseconds of the graphics card for 1920 x 1080 and 2560 x 1440, taken in turn within one run.

| | 1080p | 1440p |
| --- | --- | --- |
| a picture instead of a painted sky, also with `blend` | -0.5 | -0.6 |
| a new sky for the mirrors: once, or in each picture while `blend` or `turn` change | 0.4 | 0.4 |
| a floor over the whole picture: `orm` and `mapping = "world"` | 0.1 | 0.2 |
| the same with `vary = "tone"`; with `"turn"` | 0.2; 0.4 | 0.3; 0.4 |
| the same with a second layer; with that, `"turn"` and puddles | 0.9; 1.3 | 1.1; 1.9 |
| water over half of the picture; with `mirror` | 1.2; 2.1 | 1.6; 2.4 |
| `tinted` instead of `glass` over a third of the picture; when it is rough | 0.1; 0.9 | 0.1; 3 |
| `cut` over half of the picture | 0.8 | 1 |
| `probes` in a field with walls; in a room, with two boxes of them | 0.1; 0.2 | 0.2; 0.3 |
