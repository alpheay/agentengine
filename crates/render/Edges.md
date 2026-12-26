# Dark corners and smooth edges

```rust,ignore
view.environment.occlusion = Some(Occlusion { radius: 0.5, strength: 1., quality: OcclusionQuality::Medium });
renderer.set_quality(Quality { samples: 4, smoothing: Smoothing::Best, ..quality });
```

Both are off by default, and then nothing of them is made. In a game they are `occlusion` and `smoothing` of the `sky`.
Load a view with them before `finish_loading`, or the first picture is a Fault.

## Occlusion

Less light from everywhere (`ambient` and the reflection of the sky) in corners and where things touch. It is taken
away while a material is lit, so the sun, lamps, glow, fog and the sky keep their light, and what blends keeps all of it
where it is in front of what was measured. A bright surface gets less dark than a black one, because light goes back and
forth between bright walls.

- The light of a material needs the answer before there is any depth. So the solid scene is drawn once more at half the
  size, only its depth and with one sample. That takes 0.04 ms: most surfaces have no pixel shader there.
- `occlusion.wgsl` makes smaller and smaller pictures of the distance, finds the horizon to both sides in 1, 2 or 3
  slices, and takes the mean over 4 by 4 pixels of the same surface. Each of the 16 looks in other directions, so the
  mean has no grain, and nothing in it depends on the time.
- `include/seen.wgsl` enlarges the result for each pixel from the four that lie on its own surface.
- `radius` is in metres and never more than a quarter of the picture. So far away that it has less than 7 pixels the
  dark gets weaker, and below 2 pixels there is none. An enlarged part of a picture (`shot --around`, `--crop`) has a
  smaller radius too, and hardly any dark. Judge it in a large whole picture: `shot --size 2560x1440`.
- With a tone (`Range::Scene`) nothing outside of the picture darkens what is inside. Without one, open ground has a dark
  rim of some 10 rows where it reaches the edge of the picture, with a narrow lens above all. The contact shadow of a
  game without `occlusion` has the same. Pictures without a tone stay as they always were.
- A shader with `lighting.wgsl` or `soft.wgsl` needs nothing for it. One that moves or cuts its surface must do so in
  its own shadow (`shadow=own`), which draws the depth too. One that works out its light alone can read
  `ambient_seen()`, inside `if OCCLUDED != 0u`.

## Smoothing

| `Smoothing`, samples | Error | Crawling | Holes | Lines | ms |
|---|---|---|---|---|---|
| `Samples`, 1: `none` in a game | 4.8 | 5.9 | 7.9 | 5.3 | 0 |
| `Picture`, 1: `soft` | 3.7 | 4.0 | 6.4 | 0.6 | 0.5 |
| `Samples`, 4: `samples`, as before | 3.1 | 2.9 | 7.9 | 1.3 | 1.2 |
| `Best`, 4: `best` | 3.1 | 2.9 | 6.0 | 1.3 | 1.6 |

The first two columns are a room with torches from a camera that moves: the mean error of a pixel (of 255) against a
picture with 16 times the pixels, and how much this error changes from one picture to the next. Then the same error for
a fence that is an image with holes, and for thin lines before the sky. The time is about what 1920 x 1080 takes
more than the first line, on an Apple M5 Pro.

- `smooth.wgsl` works on the finished picture. It finds the steps in it, follows each to both of its ends, and mixes the
  neighbours by the part of the pixel that a straight line would cut off. All other pixels keep every bit. The interface
  is drawn later and flat games do not come here, so text and pixels stay sharp.
- `Best` with four samples cuts the holes of `model.wgsl` out for each of them (`fs_held`), and leaves alone the steps
  that the samples have smoothed already. A shader of your own with `shadow=own` and holes gets the same from an entry
  point `fs_held` that returns a `sample_mask`.

What was tried and left out, by the same measure:

- **Wider highlights where the normal turns within a pixel** made metal white and doubled the error (24 instead of 11 on
  a rough plate). Smoothing the finished picture calms glints better.
- **Sharpening** adds error and crawling. Nothing here blurs, so there is nothing to bring back.
- **The mean of several pictures in time** would need to know how each figure, particle and leaf has moved, and leaves a
  trail where it does not. A picture would also depend on those before it, while here equal states give equal pictures.
  One picture that stands still can have it all the same: `shot --fine 16` takes the mean of 16 pictures of one moment,
  each a part of a pixel beside the others.
