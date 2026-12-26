# Bloom, film and tables of colors

```rust,ignore
view.environment.range = Range::Scene { tone: Tone::Agx, exposure: 0. };
view.environment.bloom = Some(Bloom { strength: 0.12, halation: 0.5, ..Default::default() });
view.environment.lens = Some(Material::new(Grade { grain: 0.15, tick, lut, lut_size: 33., ..Default::default() }));
```

All of it needs [`Range::Scene`](Tone.md), is off by default, and then nothing of it is made. In a game it is `bloom`,
`halation`, `grain` and `lut` of the `sky`. A `bloom` of 1 there is a `strength` of 0.5 here.

## Bloom

A lens sends a part of all light beside its place. One hardly sees that around paint. Around a lamp of 16 one does, and
further around one of 100, so there is no threshold.

- `strength` is the part of the light that leaves its place. The picture as a whole has as much light as before: each
  pixel gives away as much as the others get from it. A bright picture gets softer, not brighter.
- `bloom.wgsl` makes 7 levels at 1080 rows, each half as large as the one before, and adds them up on the way back in the
  same texture. The last reaches a quarter of the height. More rows have more levels, and what would be finer than a
  pixel stays where it is, so light spreads equally far in every resolution. `part` says how much of the height of a
  larger picture a view shows. In a game a part of a picture (`shot --crop`) is drawn with an eighth of the height around
  it, whose lamps shine into it, and cut out then.
- **Sparks.** Of what is brighter than 16 less and less spreads: of 1000 as much as of 82. The rest stays in its pixel. So
  a spark of 1000 that is one or two pixels wide lights up its surroundings by a quarter of what it would, and when the
  camera moves by a tenth of a pixel they change by 4 of 255. One that is smaller than a pixel is hit by a sample or
  not, and flickers as it does without bloom.
- **Edges.** Bloom does not hide the steps at the edge of a lamp. `Smoothing::Best` does, see [Edges](Edges.md).
- **`glow` and `halo` rest** while there is bloom or halation. They guess where light was from a picture that ends at
  white, and light would spread twice. Without bloom they work as before.
- A lens of your own calls `bloomed(held, clip)` of `include/bloom.wgsl` before the curve. The smaller levels of
  `scene_color_texture` are not drawn in a view with bloom.

`halation` is the red ring of film: light goes through it and comes back from behind, a little beside its place, mostly
into the layer for red. It takes a sixth of the red light, a twentieth of the green and nearly no blue, and spreads it over
a hundredth of the height. One sees that before something dark. It is a share of the levels that there are anyway and
takes no time of its own.

## Tables of colors

`lut` of `Grade` is a 3D texture, red along its first side. A game reads it from a `.cube` file, and a wrong line there is
a Fault with its number. 17, 33 and 65 colors along a side are usual.

| The table takes | `tone` | for |
|---|---|---|
| finished colors, sRGB from 0 to 1 | `agx`, `neutral` | a look: `Rec.709` or `sRGB` in and out in a grading program |
| light as ACEScct, in the colors AP1 | `log` | one that brings its own curve, as those for ACES do |

- It comes last, after contrast, saturation, the tints and the vignette, and only grain after it. With `log` all of these
  and also glow and halo work on the logarithm, where a vignette of 0.22 is two stops. So leave them out of a `Grade`. A
  game leaves out those of its mood by itself, glow and halo rest there, and only what the `sky` writes counts.
- ACEScct: `(log2(light) + 9.72) / 17.52`, and below 0.0078 the line `10.54 * light + 0.073`. So 0 is 0.073, a grey of 0.18
  is 0.414, white 0.555 and a light of 222 is 1. What comes out has to be sRGB, so a table for ACES needs both transforms in
  it, reference and output. Whether such a table may be given to others is a question of its licence.
- A table that was made for other numbers than 0 to 1 (`DOMAIN_MAX 4 4 4`), and one of only one dimension, is refused.

## Grain

By brightness, as on film: most of it lies between dark and bright, none in black and white. It is computed from the pixel
and `tick`, so equal states give equal pictures, and a part of a picture has the grain of its place. A game gives it the
number of its tick: 60 a second, and it stands still when the game does. It is as large as a pixel.

`film` and the critic compare pictures, and leave the grain out of those. `Smoothing::Best` and `Picture` come after it and
take strong grain for edges: nothing is lost up to 0.3, 5 % of it at 0.5, and 14 % at 1. `Smoothing::Samples` keeps all.

## What it costs

On an M5 Pro at 1920x1080, medians on the graphics card, in a scene that has a glow without it:

| ms | none | a tone, bloom, halation, table and grain |
|---|---|---|
| the levels of the glow, or 13 passes of bloom | 0.11 to 0.16 | 0.10 to 0.17 |
| the glow in half the size | 0.02 to 0.04 | none |
| the last step | 0.05 to 0.07 | 0.12 to 0.17 |

So all of it together is 0.22 to 0.34 ms, and at most 0.11 more than what it takes the place of. The processor needs 0.07
to 0.13 ms more to record the passes. `cargo run --release -p agentengine-game --example pace -- --with film` measures it,
and `--with bloom` without the table and the grain. The first view with bloom makes three pipelines. Load it before
`finish_loading`.
