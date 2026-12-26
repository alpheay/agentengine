# Light and the curve that shows it

```rust,ignore
view.environment.range = Range::Scene { tone: Tone::Agx, exposure: 0. };
```

`Range::Display` is the default: every surface makes a color from 0 to 1 of its light, bends what is brighter, and
things blend in sRGB. In `Range::Scene` the target holds linear light, a lamp may be 20 times as bright as white, and
the lens makes a picture of it at the end. In a game that is `sky.tone`. The interface and flat games are drawn afterwards
and stay as they are.

| `Tone` | grey 0.18 | white 1 | light of 4 | of 16 | red of 4 | for |
|---|---|---|---|---|---|---|
| none, `Range::Display` | 118 | 237 | 252 | 254 | 252 80 80 | what is there already, flat colors, toys |
| `Neutral` | 118 | 243 | 254 | 255 | 254 154 154 | goods, clear colors, comics: they stay what they are |
| `Agx` | 127 | 201 | 238 | 254 | 254 136 136 | film: sun, fire, neon, night. Soft in the bright |

- **`Neutral`** leaves every color alone whose largest part is at most 231 of 255. A product under a white light of 1
  is at most 4 of 255 away from what its color says, in the dark parts, and the display range is as much.
- **`Agx`** turns strong light white and keeps its hue: red, green and blue by less than 12 degrees up to a light of 16.
  Orange turns towards yellow, as a flame does. Everything loses a fifth of its color. In the scenes looked at, a
  saturation of 1.25 and a contrast of 1.15 bring that back, with the same mean brightness.

## What to change in a scene

- An `exposure` counts in light, before the curve. In the range of the display it multiplies the sRGB, which is about
  twice as strong. So 0.45 becomes 0.9.
- `standard.wgsl`, `Standard` in Rust, adds a sun with shadows to a surface that is encoded already, as Godot's
  compatibility renderer does. In light the two are added first, so a wall with both is darker, and the sun may need 1.5
  to 2.5 times its energy. The materials of a game (`soft.wgsl` and what builds on it) never did that and need nothing.
- What only shines, such as fire, adds up to 6 times white. Neutral makes it pale, AgX keeps it warm.
- Give lamps and signs the strength they have. 4 is a sign, 16 a bulb that one cannot look into. The `emission_energy`
  of `Standard` counts in light too. In the range of the display it multiplies the sRGB.
- A white lamp has all of its glow and halo from a light of 2 on, and none up to 1.2, which is white paint in the sun:
  the target cannot tell the two apart. In the range of the display 1 is enough. The exposure counts here too.
- A picture of a sky ends at white. With `Agx` its sun and clouds are thus 201 of 255 and grey beside a white wall in
  the sun, and `strength` makes all of the sky brighter. With `Neutral` they are 243.

## A shader of your own

`lit()`, `soft_lit()`, `unlit()` and `surface_exit()` work in both ranges, and so does every shader that ends in one of
them. One that makes its color alone is a Fault when a view with a tone loads it, with the name of the file. So is one
that goes on with the color of `lit()`, `soft_lit()` or `unlit()`, which is light then, and encodes the result itself:

```wgsl
var s = soft_surface(glow);                            // Or lit_surface(), unlit_surface().
s.color += more;                                       // Light, in either range.
return surface_exit(s);
```

The check finds sRGB that leaves `fs`. It does not find light that was decoded on the way as if it were sRGB. The way
out and back is in `include/range.wgsl` and `include/frame.wgsl`:

```wgsl
return vec4f(light_to_scene(light), alpha);            // Light to what the target holds, in either range.
let behind = scene_light(SCREEN_UV);                   // What is behind, as light.
let same = srgb_to_linear(scene_color(SCREEN_UV).rgb); // The same. scene_color() is sRGB in both, also above 1.
```

- A light of its own that is not from `lit()` needs `light_to_scene` too. `scene_alpha(alpha, held)` gives a veil that
  blends in light the look that it had in sRGB, as far as one number can.
- A shader with `pass=post` gets the curve with `scene_color()`. One that wants light reads the target itself and
  gives it to `tone_curve()`.
- The cube that metal mirrors stays sRGB with a shoulder in both ranges, because it has 8 bits. So a sun in a mirror
  is white and not blinding.
- `SCENE_LIGHT` is an `override`, so a pipeline for the default has nothing of all this in it.

## The order of the last step

`grade.wgsl` has it at its top, with the place for what may come: what spreads or hides light (fog in beams, the
blur of a lens, [bloom](Bloom.md)) comes before the curve, and what belongs to the picture (a table of colors, grain) at
the end. Glow and halo come after the curve and look for what is bright by `glare_color()`, see above for how strong a
lamp has to be. With bloom they rest.

`Tone::Log` is no curve but the light as numbers from 0 to 1, for a table of colors that brings one, see
[there](Bloom.md#tables-of-colors).

## How it is stored, and what it costs

- `Rg11b10Ufloat`, with four samples like all else, and `Rgba16Float` only for a background that is seen through. Both
  hold light up to 8192: no number or an endless one ends there, before a blur spreads it. The small one has no
  sign, no alpha, and steps of 1 to 2 of 255 in smooth places, up to 4 in a deep blue under `Neutral`.
- At 1920x1080 with four samples on an M5 Pro, a scene without a lens takes 0.07 to 0.09 ms more, because one step comes
  on top, and one that has a lens 0.02. While the graphics card runs at a lower clock it was up to 0.19.
  `cargo run --release -p agentengine-game --example pace -- --with tone` measures it.
- A view with a tone has its own pipelines. They are made when one asks, so load such a view before `finish_loading`,
  and call `Particles::for_light` in place of `for_scene`, or both if another view has no tone. Another curve or
  exposure needs none. In a running game the first `set` of a `sky.tone` holds one picture up for that, 1.7 s in a scene
  with something of everything.

## Edges

Four samples are averaged as light. At the edge of something 16 times as bright as white, one sample of it is enough to
make the pixel bright, so its steps show almost as without samples, with a rim in its full color. That is the same
as in the range of the display, where such a thing is cut off at white, only the rim is new. `Smoothing::Best` works
after the curve and calms the longer ones. Two other ways were left out: a mean that weighs each sample by its
brightness needs all samples in memory, and a curve within the target would no longer be light, which all that comes
before the curve needs.
