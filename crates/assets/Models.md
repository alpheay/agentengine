# Models

- What has no place in the engine is a plain sentence in `Model::notes`. A fault is only what would make the picture
  wrong: a damaged file, compressed vertices, an extension the file requires.
- Vertices keep their 4 strongest joints. Surfaces without normals become flat, as glTF demands. Tangents
  that are missing are computed by `Model::tangents_of`, not while cooking.
- Colours of materials and vertices are sRGB numbers here. Vertex colours stored as bytes are taken as they
  are, others are converted from linear. Every texture repeats, whatever its sampler says.
- `extras` add what glTF lacks: `id` and `visible` of a node, `lods` of a surface, `shader`, `color`, `glow`
  and `lens` of a material, `events` (`[{"time": 0.2, "name": "footstep"}]`) of an animation.
- New fields of `Model` are optional and not written when empty, so old files cook to the same content. A
  test compares it bit by bit.

## Coarser versions

A file with 10,000 triangles or more gets them by itself: up to three for each surface from 256 triangles on. A file
that brings `extras.lods` keeps its own and gets no others. `lods` in `[[model]]` turns it on or off.

- They use the vertices of the file, so they cost only corners: about a third more, and a seventh more bytes in
  the pack.
- `Lod.edge` is how far a version is off at most, in the units of the mesh. It is measured in both directions after
  the version is made, and a loose piece that is left out counts with its whole length. The renderer takes a version
  when that is less than a pixel on the screen. `lod_bias` of a node moves that point.
- A picture on the surface must not slide, and shades of normals and colors must not move, by more than the surface
  itself. A surface with bones is measured with bent joints too, and morph targets count at their full strength.
- Open edges shrink only along themselves. Where two surfaces of a model meet, the edge stays as it is, so there are no
  gaps. Seams of a picture stay closed.
- A version that saves less than three tenths is not made. A surface that cannot shrink says why in `Model::notes`, and
  `check --model` shows it: faces with corners of their own, as without smooth normals, and loose pieces such as leaves.

What it saves, on an Apple M5 Pro at 1920 x 1080 with four samples: 60 heavy models (38,000 to 90,000 triangles each)
between 12 and 150 metres away were 3.9 million triangles and 7.7 million for the shadows, and are 0.9 and 1.7 million.
The graphics card took 9.0 ms for a picture and takes 5.6 ms. A million triangles are about 0.4 ms, so 30 copies of a
model just below the limit cost less than 0.4 ms with their shadows, and versions of it would save a part of that.

Each copy of a model with 2,000 triangles or more is a draw of its own, so that it is as fine as it needs. 200 draws
more did not show in the time of the processor. The copies of a smaller one share a draw, and the nearest decides.

Eight files with 363,000 triangles together took 0.02 s to cook and take 0.18 s, on 18 processors. Only a changed file
is cooked again. The renderer brings the corners into the order that suits the graphics card when it uploads them, so
the cooker does not.

**The same bytes everywhere.** `src/levels.rs` uses only `+ - * /`, square roots and comparisons, which IEEE 754 defines
to the last bit, no `mul_add`, nothing of `libm`, and nothing that depends on the number of threads. Tests hold the
hashes. They are equal on ARM and, in an emulated processor, for x86-64. A real Windows computer has not run them yet.

## Pictures inside a model

They are kept as they are, or with `compress = true` in blocks: BC5 for a picture that is only for bumps, BC7 for all
others, a quarter of the memory. That happens from 512 x 512 texels on, with sides that 4 divides, and only when the
blocks look like the picture (a mean error of 4 of 255 at most): tiny patches of flat colors stay as they are.
It is off without a rule, because it changes the picture of a game by a little. `agentengine new` writes the rule.
