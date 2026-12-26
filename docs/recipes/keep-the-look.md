# How do I give my game the look of a picture, and keep it while I change things?

<!-- words: look, look dev, lookdev, art direction, style, style guide, reference, reference image, concept art, mood board, palette, color palette, color script, color grading, post processing, exposure, brightness, contrast, silhouette, readability, player hard to see, key light, fill light -->

Take a picture that looks right: a concept, a still of another game, or a shot of your own on a good day. This measures
it, and writes what it has as limits into `assets/lookdev.toml`:

```sh
agentengine critic --look --from concept.png "act title/play click; step 60"
```

It keeps what is played too, so the same place is measured another day. `--scene dunes` begins in a scene.

From then on this measures the game, says what is not as it shall be, and draws both side by side:

```sh
agentengine critic --look
```

```text
`dunes` at tick 60: 2 of 6 limits of assets/lookdev.toml are broken
FAIL brightness 0.646, wanted 0.4 to 0.5: too bright
     fix: sky.exposure = -0.3 (now 0.12) in assets/scenes/dunes.toml:11. Tried: brightness 0.475
FAIL palette.teal 0, wanted 0.05 to 0.3: no teal
     fix: in the light above: give teal to something that has no color of the palette: `tree` 0.034 (olive #6c7d2d)
ok   contrast 0.233, palette.red 0.007, palette.sand 0.401, others 0.074
```

- A light that is told was tried: write it down, and the check passes. For colors and the player it says whose they are.
- Look at the picture too. The numbers can all be right, and the game is still not beautiful.
- You can write the file yourself, in the words of an artist. A color counts in light and in shadow, black, grey and
  white are always allowed, and a scene can have its own: `[scenes.cave]`. `agentengine describe lookdev` has all.
- What is near a color but has another name is one of the `others`: `red` does not take the terracotta too.

```text
key_to_fill = [3, 6]        # The light is so many times as strong as the shadow. 2 is soft, 8 is dramatic.
contrast = 0.12             # The player against what is behind, along the outline.
others = 0.1                # At most a tenth has other colors.
[palette]                   # Least and largest part of the picture.
teal = [0.3, 0.6]
sand = [0.1, 0.3]
red = [0.002, 0.02]
```

`agentengine critic --look --check` fails when something is not kept, and `play.lookdev()?.check()?` does it in a test of
cargo. When light itself is the riddle, `why-it-looks-wrong` takes the picture apart.
