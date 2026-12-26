# Light that goes from wall to wall

```rust,ignore
let grid = ProbeGrid { center: Vec3::new(0., 1.5, 0.), size: Vec3::new(8.4, 3.4, 4.4), spacing: 1. };
view.environment.probes = Some(Arc::new(Probes { grids: vec![grid], ..Default::default() }));
```

A probe is a point that knows how much light comes to it from each side. A surface within the grid mixes the eight
around it, and takes that in place of `ambient`. In a game that is the component `probes`, see `agentengine describe
probes`. `None` is the default and costs nothing: no pipeline, no pass, no byte of the pictures.

One grid and several are two kinds of view. `Renderer::load` and `preload_with` make all pipelines for the kinds that they
are given, also those of a bake. A game does not load in advance: without a cache of the system the first picture of a
window with probes waits for its pipelines, 0.8 s on an M5 Pro, as the first one with `air` does. A small grid in the scene
of the title takes that to the start.

## What is worked out, and when

1. **What each probe sees.** The solid scene is drawn from every probe into six pictures of 16 x 16: color, normal, own
   light and distance. That is done once, and again when something solid changes. *A bake.*
2. **Where the light of each source goes**, each alone and white: the sky, what shines by itself, each direction of a
   sun and each lamp with its shadows, then three times from wall to wall. That needs no drawing of the scene but for the
   shadows. *Lit once for each place of a lamp.*
3. **The sum**, with the colors of this picture. So a lamp that flickers, changes its color or goes out costs a sum of a
   few numbers and is right at once.

| What changes | What it costs |
|---|---|
| Color and energy of a lamp, of the sun, of `ambient`, `ambient_along` | nothing |
| A lamp goes on that was off when the scene was baked | nothing |
| A lamp or sun goes where none was yet | step 2 for this one |
| It goes where one was before | nothing. 6 MB of that are kept, for 500 probes 260 places |
| A node of `Probes::layers`: its place, mesh, material, or whether it is there | everything |
| A node of another layer | nothing. It takes the light, and neither throws any back nor stops it |

A picture is what follows from the scene, whatever was drawn before: it waits until the probes are right. With
`renderer.wait_for_probes(false)`, as games do in a window, each picture only does one step of a bake and shows the light
of before until the new one is there. The last step has all lamps at once, and a lamp in a new place holds up its picture.

A sky that is brighter on one side counts as six sources, one for each side. So one that turns into another costs nothing.

`renderer.keep_probes(store)` keeps bakes between two starts, by a name that holds everything of influence: meshes,
materials with their pictures, the text of the shaders, places, the grids and the version of this code. It begins with
`Probes::name()`, that of the grids alone, so a store can tell the old bakes of a scene from those of another. The light
of a lamp gets into the file when two pictures one after the other have it in the same place, or the first one of a bake.
So a lamp that swings is worked out in each picture, but not written.
`renderer.probes()` tells where the probes are, their light, and what the last bake took. A picture without probes has none.

## Why no light comes through a wall

Each probe keeps one over the distance to what it sees, in the same six pictures. That number changes evenly along a flat
wall, so what lies between two texels is exact there, and a probe behind a wall gets the weight 0 and not a small one. A
point asks 10 cm in front of its surface and 5 cm nearer to the eye, as a smooth edge has pixels whose middle lies within
the next wall. A point that no probe sees is dark. Probes that lie within something move out through its nearest side, up
to half a cell, or count for nothing.

Asking eight probes for each pixel would take too long. So each cell has 2 to 12 parts along each axis, 13 cm wide up to
a spacing of 1.5 m, and `sort` in `probes.wgsl` finds out for each who sees all of it, by up to 125 points and by the
walls themselves. That is nearly always one probe, two beside each other, four of a side or all eight, and the card mixes
those by itself, in three samples of a texture. Where a wall goes through a part, a plane within the wall tells on which
side the light is. If none of the eight sees a part, the nearest one outside of the cell that does stands for them. Only
where a probe sees half of a part, or two rooms meet, are they asked one by one. That is one pixel in twenty or so.

Light is kept as a square: a white surface that faces along `n` throws back `(dot(xyz, n) + w)^2`. So it is never below
zero, takes no division, and the card may mix it.

A rough surface takes its sheen from the probes too. Without them it mirrors the sky, also under a roof. A polished one
still does, up to a `roughness` of 0.3, as light from everywhere shows no shapes.

## Limits

- 8192 probes in up to 16 grids, and 250 beside each other. On an M5 Pro 500 take 0.4 s, and 2.7 MB on the disk. 6900
  take 2 s with a wide spacing, and then one picture of a window waits for most of that.
- Reading them takes 0.12 ms of a picture of 1920 x 1080, and 0.2 ms where walls fill all of it, or 0.24 ms with two grids
  there. 2560 x 1440 takes 0.2 and 0.3 ms. A slow clock of the card doubles that, as it does with all else.
- A wall holds the light back from 20 cm on. A thinner one does too where the probes are asked, and not surely elsewhere.
- Every room needs a probe that sees it, and a corner that none sees is black. Three along each side of a room are good.
- What a probe sees ends in steps of about 15 cm, as coarse as its small pictures, for example on a wall beside the end
  of a roof. A smaller `spacing` makes them smaller and weaker.
- The light of a grid goes over into that of outside within half a cell beyond it. What faces away from the grid has the
  light of outside at once. So let a grid end in the outer walls. The ground before an open door still has a little of
  the light within, up to half a cell far.
- As in the picture, nothing nearer to a lamp than a 64th of its range stops its light, or than `LampShadow::near`. With a
  range of 12 m that is 19 cm: a lamp that is nearer to a wall than that also lights the room behind.
- Through a gap that is narrower than a tenth of the way to a lamp comes less than two thirds of its light, and through a
  very narrow one nothing. With a range above 15 m that begins at a twentieth. A lamp more than 100 m away can light a
  corner of a closed house a little.
- Light is smooth: a probe tells from which side most of it comes, not that a small window throws a sharp patch. The
  shadows of the sun and the lamps are as sharp as before, they are not in the probes. Only what they throw back is.
- What blends, assemblies (`Assembly`), figures and shaders that read the scene behind them throw no light back. A shader
  without `surface_exit` stops light and is black.
- Particles and the air still take `ambient`.
