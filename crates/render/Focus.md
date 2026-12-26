# A lens that is sharp at one distance

```rust,ignore
view.environment.range = Range::Scene { tone: Tone::Agx, exposure: 0. };
view.environment.focus = Some(Focus { distance: 3., opening: 0.085 / 1.4, ..Default::default() });
```

What is nearer or further away gets blurred, every point into a disc. `opening` is how wide the lens is open, in metres:
its focal length by the f-number. In a game it is `camera.focus`, `lens` and `aperture`. It is off by default, and then
nothing of it is made.

## How large the discs are

A point at the distance `z` becomes a disc with the radius `opening * |1 / distance - 1 / z| / (4 * h)` in parts of the
height of the picture, where `h` is half of the height that one sees a metre away. That is what a real lens does on a
sensor 24 mm high. So a picture is as blurred in every resolution, and `part` says how much of the height of a larger
picture a view shows.

| lens, aperture, focus | what is endlessly far away | |
|---|---|---|
| 85 mm, 1.4, 3 m | 0.036 | a face before a street with lamps |
| 50 mm, 2.8, 3 m | 0.006 | a scene of a film |
| 24 mm, 2.8, 3 m | 0.0014 | sharp but for the last bit |
| 50 mm, 2.8, 0.3 m | 0.062 | a coin on a table |

**No disc is larger than 0.035**, 38 pixels at 1080 rows. A larger one needs more looks to stay smooth, and that is time.

## How it is made

`focus.wgsl` takes the picture apart at half the size, blurs what is behind the focus and what is before it, each with 37
looks into its disc, and lays both over the sharp picture. All of that is in light, also before a target for the display.

- **Before the focus** things spread over what is behind them, beyond their own outline too. What they hid is guessed from
  what is beside them.
- **Behind the focus** nothing gets over something sharp, and nothing sharp shines into the blur. The outline of what is
  sharp, a hair or a fence, keeps its own color and only what is behind it changes. What is blurred a little stays before
  what is blurred much, with an outline as soft as its own disc.
- **Lamps** keep their light. In `Range::Scene` one of 20 is a bright disc. In `Range::Display` it was cut off at white
  before the lens, so what is almost white counts as ten times as bright there. It looks right for lamps, and a white wall
  in the sun gets a little wider. Take a tone for bright lights.
- Of a light above 32 less and less spreads, or a glint of one pixel would be a white disc for one picture.
- It comes after everything of the scene and before [bloom](Bloom.md), which spreads the light of the discs. What is drawn
  over the scene, such as text, stays sharp.

## What has no depth of its own

| | is as blurred as |
|---|---|
| the sky | what is endlessly far away |
| solid things, also with `alpha` cut out, water and other surfaces that write depth | itself |
| glass, fire, smoke, sparks | what one mostly sees in that pixel: itself where it covers more than about half, and what is behind it where it covers little |
| additive light | itself where it is bright |
| decals, heat haze and all that reads the scene | what is behind it |

- So a fire in front of a far wall is sharp when the focus is on it, and a clear window does not make the street behind it
  sharp.
- Something behind the focus that one sees through a nearer pane has one size with it, and through a veil that covers half
  of it something in between.
- A shader of your own that blends has to end with `surface_exit` of `include/exit.wgsl`. Without it, it is as blurred as
  what is behind it. A [`Guest`] draws its depth in `draw_depth`.
- A background that one can see through keeps its sharp outline, because the lens leaves its alpha as it is.
- `Projection::Orthographic` is sharp everywhere.
- The disc of a lamp is made for each distance behind it anew. Where a wall behind it ends before the sky, its edge has a
  step of a pixel or two.

## What it costs

More for a picture of 1920x1080 with 4 samples on an M5 Pro, in ms on a graphics card at its full clock. At a lower one,
where the scene itself takes twice as long, it is twice as much. The second part is the depth of what blends.

| | |
|---|---|
| a person before a street with lamps, 85 mm and 1.4: all that is behind has the largest discs | 0.62 |
| the same at 8 | 0.37 |
| 1.4, sharp at the far wall of a room: half of the picture is before the focus, and there is a bottle of glass | 0.67 + 0.09 |
| 1.4, sharp at a fire with smoke, sparks and a pane | 0.57 + 0.18 |

- It is about the same for every scene, and goes with the pixels. What blends is drawn once more at half the size.
- The pictures of it take about 26 MB, and the processor records 8 to 10 more passes: 0.3 ms with a tone in the camp of
  `cargo run --release -p agentengine-game --example pace -- --with focus`, which measures both.

The first view with a focus makes seven pipelines and one for each kind of material in it that blends. Give it to
`preload_with` before `finish_loading`. Particles have their own: call `Particles::for_focus` after `for_scene`. Without a `focus` there is no pass, no picture and no pipeline, and what one sees is
the same bit for bit.

[`Guest`]: src/renderer/guest.rs
