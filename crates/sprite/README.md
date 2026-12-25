# agentengine-sprite

Everything a flat game needs to draw its world: images, clips, tile maps, shapes, text, lamps and a camera.
All of it is plain data on entities with a `Transform2`. X is right, Y is up, and sizes are in units of the world.

```rust
use agentengine_core::{Color, Vec2};
use agentengine_sprite::*;
use agentengine_world::{Transform2, World};

let art = Art::default(); // Or Art::new(source): a closure or a type that reads images and texts by path.
let image = Image::from_fn(48, 16, |_, _| Color::ORANGE);
art.insert("hero.png", image, Sheet::grid(16, 16).clip("run", 0..3, 12.))?;
let mut world = World::new();
// Begin with shapes. They need no image.
let ground = world.spawn("ground");
world.with(ground, Transform2::at(Vec2::new(0., -2.)));
world.with(ground, Shape2::rect(20., 1.).fill(Color::html("#3b5d38")).edge(Color::BLACK, 0.05));
let hero = world.spawn("hero");
world.with(hero, Transform2::default());
world.with(hero, Sprite::new("hero.png").layer(1)).with(hero, SpriteAnimation::new("run"));
let camera = world.spawn("camera");
world.with(camera, Transform2::default()).with(camera, Camera2::new(12.).follow(hero));

let mut past = Past::default();
art.load_world(&world)?; // While the player waits.
// Every step of the game:
past.remember(&world);
let events = animate(&mut world, &art, 1. / 60.);
follow(&mut world, 1. / 60.);

// Every picture, half way between two steps. The first two need no graphics card.
let shot = Shot::new(&world, &art, [1280, 720]).between(&past, 0.5).time(3.);
println!("{}", inspect(&shot)[0]); // hero: sprite hero.png 0 at 610,330 size 60x60 layer 1
let here = pick(&shot, Vec2::new(640., 460.)); // What lies there, from front to back.
let place = shot.look().to_world(Vec2::new(640., 360.)); // And `to_screen`.
# fn draw(shot: &Shot, view: &wgpu::TextureView) -> agentengine_core::Result<()> {
let gpu = agentengine_gpu::Gpu::headless()?;
let mut renderer = SpriteRenderer::new(&gpu, wgpu::TextureFormat::Rgba8Unorm)?; // Compiles all shaders.
let image = renderer.picture(&gpu, &shot.overlay(Overlay::ALL))?; // RGBA8, for a test or for you.
let mut graph = agentengine_gpu::Graph::new(&gpu, 0)?;
renderer.draw(&gpu, &mut graph, shot, view)?; // To a window or a texture.
graph.submit(&gpu)?;
# Ok(()) }
# assert_eq!(world.label(here[0].entity), "ground");
# assert_eq!(inspect(&shot)[0].to_string(), "hero: sprite hero.png 0 at 610,330 size 60x60 layer 1");
# Ok::<(), agentengine_core::Fault>(())
```

| Component | What it is |
| --- | --- |
| `Sprite` | An image, a frame or a region of it; tint, flips, stretch, blend, flash, outline, dissolve |
| `SpriteAnimation` | Plays the clips of the sheet; `animate` moves it on and gives the events of frames |
| `Shape2` | Rectangle, circle, capsule, polygon or line with a filling and an edge |
| `Text2` | Text in the world. Panels and menus belong to the `ui` crate |
| `Tilemap` | Layers of tiles out of several sets; terrain that chooses its tiles; `rects(&art, "solid")` for physics |
| `Camera2`, `Parallax` | Height in units, pixel art modes, limits, following, shaking (`Shot::shaking(0.)` for whoever cannot bear it); layers far away |
| `Light2`, `Ambient2`, `Occluder2` | Lamps and cones with shadows. Without any, everything is as bright as its colours |

## Files

`hero.toml` beside `hero.png` says what is in the image. See `Sheet` for all fields. The JSON export of Aseprite is
read when it is called `hero.json`, and `load_tiled` reads `.tmj` maps with their `.tsj` sets.

```toml
grid = { size = [16, 16] }
clips.run = { frames = "0-5", fps = 12, events = { 2 = "step" } }
tags.solid = "8-15"                                 # For tiles.
terrains.grass = { kind = "nine", tiles = "16-24" } # A map says "grass", and each tile sees its neighbours.
terrains.floor = { kind = "one", tiles = [0], vary = { 0 = [0, 0, 1, 2] } } # Not every tile looks the same.
terrains.earth = { kind = "one", tiles = [0], deep = { 1 = [1, 1, 2], 4 = [3] } } # Others 1 to 3 and 4 cells below.
slopes = { 30 = [0, 1] }                            # Ground that rises to the right: `Tilemap::slopes`, for physics.
```

A map is text too: `Tilemap::from_text("tiles.png", "gg..g", &[('g', "grass")])`. A tile `12xy` is number 12 with both
flips, and `1:12` is from the second set. `problems(&world, &art)` lists wrong names, frames, clips and tiles.

## Rules

- `animate` and `follow` are the only functions that change the world. They are deterministic. Drawing only reads.
- In front is the higher `layer`, then the higher `order` (or what stands lower with `by_y`), then text before
  sprites before shapes before tiles, then the later entity.
- An image that is missing shows as a pink and black square, and `problems` and `Art::problems` name it.
- Pixel art has even squares at every zoom, smooth art (`filter = "smooth"`) has mipmaps, and no line is ever between
  two tiles. `PixelPerfect::Snap` keeps the squares on whole pixels, `Retro` draws in the size of the art.
- `SpriteRenderer::new` compiles everything. Images go to the graphics card in `load` or when they are first seen.
- A 3D scene comes behind with `shot.over()`, and in front with `paste`. `draw_with` lets others draw between layers.
- Colours blend as in an image editor, and in linear light if the target has sRGB. Lamps always add in linear light.

## Speed

Apple M5 Pro, 1920 x 1080, release, median of 90 pictures (`--example sprite_times`), under other load. GPU: two runs.

| Scene | CPU ms | GPU ms |
| --- | --- | --- |
| 10,000 / 100,000 / 500,000 moving sprites, all visible | 0.4 / 2.3 / 9.4 | 0.7 / 3.5 to 6.4 / 10.2 to 14.8 |
| Map of 1,000 x 1,000 tiles, 34 rows or all of it visible | 0.07 | 0.2 to 0.3 |
| 100 lamps / with shadows of 150 walls and 200 things | 0.1 / 0.4 | 0.8 / 3.0 |

`--example scenes -- <folder>` draws four scenes. The tests keep their pictures in `AGENTENGINE_PICTURES=<folder>`.
