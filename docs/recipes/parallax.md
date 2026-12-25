# How do I make a background with depth, in several layers?

<!-- world: flat -->
<!-- words: parallax, parallax background, ParallaxBackground, ParallaxLayer, Parallax2D, background, scrolling background, layers, mountains, clouds, hills, sky, depth, repeating background, endless background -->

A `parallax` moves what the entity shows slower than the camera: 1 goes with the world, 0 stays in the picture.
Everything of a layer has the same number, and a low `layer` puts it behind the level. A place is where it stands while
the camera is at `[0, 0]`: with 0 it counts from the middle of the picture, as for the sun here, and with 0.35 a mountain
at 8 stands at 15 for a camera at 11.

```toml
[entities.sun]
at = [6, 4]
shape2 = { form.circle.radius = 0.9, fill = "#fff3c4", layer = -40, lighting = "unlit" }
parallax.factor = [0, 0]

[entities.cloud]
at = [[-6, 4.2], [1, 5.2], [9, 4.6], [17, 5.4], [25, 4.2]]
shape2 = { form.rect = { size = [3, 0.9], corner = 0.45 }, fill = "#ffffffcc", layer = -30 }
parallax = { factor = [0.2, 0.2], drift = [-0.15, 0] }

[entities.mountain]
at = [[-7, -1], [0, -1], [8, -1], [15, -1], [23, -1]]
shape2 = { form.polygon = [[-6, 0], [-1, 6], [1, 4.6], [2.4, 5.6], [7, 0]], fill = "#7fa6c9", layer = -20 }
parallax.factor = [0.35, 0.5]

[entities.hill]
at = [[-2, 1], [8, 1], [17, 1], [27, 1], [36, 1]]
transform2.scale = [2, 1]
shape2 = { form.circle.radius = 3, fill = "#5f9e78", layer = -10 }
parallax.factor = [0.65, 0.8]
```

With pictures it is `sprite = { image = "hills.png", layer = -10 }` and `parallax.repeat_x = true`, and one entity is an
endless layer. No code is needed; `flat/platformer` has finished backgrounds.

```sh
agentengine run "step 5; hold d; step 90; release d; shot; expect world/player/transform2/position/x > 9; expect world/hill-1/parallax/factor/x > 0.6"
```
