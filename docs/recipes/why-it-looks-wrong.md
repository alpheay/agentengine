# Why does my scene look flat, dark or wrong?

<!-- words: buffer visualization, view mode, lit, unlit, frame debugger, RenderDoc, G-buffer, albedo, normals, inverted normals, inside out, roughness, flat lighting, too dark, burnt out, z-fighting, flickering surfaces, light leaking, light through wall, overdraw, shader complexity, wireframe, triangles -->

A picture shows that something is wrong, and not whether the color, the normals or the lamp is to blame. `passes` takes
it apart, and says first in words what is wrong, whose it is and what to do:

```sh
agentengine run "step 60; passes"
agentengine shot --pass normal --around chest
agentengine sheet orbit --around chest --pass albedo,normal,roughness
```

- **Flat**: look at `roughness` and `lighting`. One grey in `roughness` means that wood, metal and cloth shine alike.
  One grey in `lighting` means that the light comes from everywhere: less `ambient`, a lower sun, or a lamp from the side.
  In rooms it needs `probes`: see `light-in-rooms`.
- **Dark**: when `lighting` is bright and the picture is not, the colors are too dark. No real surface is darker than
  `#202020`. When `lighting` is dark, it needs a lamp or more `ambient`, and with `probes` a point in this room.
- **Lit from the wrong side**: in `normal` what faces up is green, to the right red, to the camera blue. A model that
  has the opposite color is inside out.
- **It flickers**: two surfaces lie in one plane. `passes` names both. Move one by a centimetre.
- **Light where none can be**: a lamp without `shadow = true` shines through walls.
- **Slow with much glass or many leaves**: `overdraw` shows how often each pixel was drawn. See `slow-frame`.

`agentengine help passes` tells what each one shows. A flat game has only the picture itself.
