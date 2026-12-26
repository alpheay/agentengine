# Shadows of particles

```toml
[emitters.smoke]
shadow = 0.7
```

What the particles hide of the light is missing behind them, before the sun and before every lamp with a shadow: on the
ground, on glass, water and grass, in air that one can see, and on other particles that are `lit`. 1 takes as much as they
cover, and 0, which every emitter has without the line, nothing. It belongs to one emitter, so the smoke over a fire can have
it and the flames that shine do not.

A game of `agentengine-game` shows it by itself. In a program of your own a view has to ask for it, because all shaders that
get light are others then:

```rust,ignore
particles.read("plume", "effects/plume.toml", text)?;      // Before `for_scene`, which makes the pipelines for it too.
particles.for_scene(&gpu, &renderer, 4)?;
view.environment.guest_shadows = particles.casts();
```

## What to expect

- It is soft and has no grain, however thin the smoke is. A place inside of the smoke gets a part of the light.
- It belongs to the tick of the picture, also after `seek`, and does not crawl when only the camera moves.
- The smallest thing with a clear shadow is four texels of the shadow map wide. What is smaller gets a wide and faint one,
  and does not flicker. Leaves of 20 cm are clear beside a lamp and near to the camera, and faint in the far map of the sun.
- Particles that the camera does not see still cast one, as long as `fade` does not hide them because they are far away.
- Smoke with the lamp in its middle takes nothing from that lamp.
- A `Spot { shadow: true }` and lamps with `Node::casts` have it. Lamps without a shadow go through smoke as through walls.
  `lit` particles behind the smoke get it only from the sun and from lamps with `Node::casts`.
- Flat games have none.

## How it is made

A light looks at the particles, and every texel adds up how much of its light they take, times 1, the depth and its square.
The order does not matter, so nothing is sorted. From the three sums a pixel knows how much is lost, where the middle of the
smoke is and how thick it is. `include/smoke_map.wgsl` of agentengine-gpu has the formula, `shaders/cast.wgsl` fills the map.

These maps lie beside those of the solid things, with half of the texels each way and 8 bytes each, and are drawn anew for
each picture. So the map of a lamp that stands still is kept, whatever smoke moves in its light. They are made with the
first smoke that needs them: 32 MB for the sun of a game, whose map has 4096 texels, or 8 MB with `fine = false`, and
32 MB for the lamps with their usual atlas.

The other way is to draw a part of the pixels of the smoke into the depth maps, in a pattern. It was tried: the pattern shows
as grain in the shadow and as stripes on lit smoke, two layers of smoke are as dark as one or need noise, and all maps
of lamps that it reaches have to be drawn again in every picture. It took as long.

## What it costs

`cargo run --release -p agentengine-particles --example shadows -- FOLDER` draws smoke, fire, leaves and sparks under a low
sun and beside a lamp, with and without it, and prints a table. On an Apple M5 Pro at 1920x1080 with 4 samples, with the
maps of a game and with other work on the computer:

| | the maps | the whole picture |
|---|---|---|
| before the sun | 0.07 to 0.25 ms | up to 0.3 ms longer |
| before a lamp | 0.05 to 0.15 ms | up to 0.4 ms longer |
| 40 columns of smoke before the sun | 0.1 to 0.2 ms | 0.2 to 0.35 ms longer |

With 2048 texels the maps of the sun take 0.02 to 0.1 ms. A good part of the last row is `lit` smoke that looks into the
map for each of its layers. The processor takes 0.02 to 0.05 ms for an effect. Without a `shadow` in any effect no shader,
pass, map or pipeline is there for it.
