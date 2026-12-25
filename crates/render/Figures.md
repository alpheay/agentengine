# Models and figures

`models` turns a file that `agentengine-assets` has read into something to draw. `skin` bends it.
[agentengine-animation](../animation/README.md) says how: it gives the matrices and morph weights.

```rust
# use agentengine_core::Result;
# use agentengine_render::{Scene, models};
# fn main() -> Result<()> {
use agentengine_animation::{Animator, Library, Poses, animate, mannequin};
use agentengine_world::{Transform, World};

let mut world = World::new();
let hero = world.spawn("hero");
world.with(hero, Transform::default()).with(hero, Animator::playing("mannequin", "walk"));
let (library, mut poses) = (Library::with_mannequin(), Poses::new());

// Once for each model. The closure finds the texture of an image, see `models::texture`.
let materials = models::materials(mannequin(), |path| panic!("no image {path}"))?;
let skin = models::skin(mannequin(), &materials)?;
// Once for each entity.
let mut scene = Scene::new();
let figure = skin.figure();
let node = scene.add(figure.mesh());

// In each step.
animate(&mut world, &library, 1. / 60.);
poses.update(&world, &library);
// In each picture, between two steps.
let shown = poses.figure(hero, 0.5).expect("it has an animator");
figure.pose(&shown.matrices, &shown.morphs)?;
scene[node].transform = world.global(hero);
# Ok(())
# }
```

For something that stands still take `models::mesh(&model, &materials)?`, also for `MultiMesh`.
`models::lights(&model)` gives the lamps of a file. Without a file, `Skin::new(mesh, bends, joints)?` takes a
mesh with four joints and weights for each vertex, and the offsets of morph targets.

Call `models::shaders(&mut shaders, folder)?` before `preload`, and show one figure of each model while
loading. The first one uploads the mesh.

| glTF | Here |
|---|---|
| base colour, metal, roughness, normal, occlusion, emission | factors and images, `models::Look` |
| `alphaMode` | `OPAQUE` and `MASK` are solid, the shadow of `MASK` has the holes. `BLEND` has no shadow |
| `doubleSided` | off hides back sides |
| `KHR_materials_unlit`, `KHR_texture_transform`, `KHR_materials_emissive_strength` | yes |
| `KHR_lights_punctual` | points and spots. A sun belongs to the `Environment` |

Change the look in the list of materials before the meshes are made, or give a node its own with
`material_override`, or with `surface_overrides` for some of its surfaces: figures of one skin then share the mesh and
differ in their materials. A shader of the game works on a figure like on any mesh.

`agentengine-game` does so for its components:

- `look = { colors = { skin = "#8d5524", "#da4045" = "#2b5da8" } }` gives a new color to a material by its name, or to a
  color of the picture and its shades. `describe knight.glb` lists both. A gradient stays one: what was darker than the
  color is as much darker than the new one. `texture` is another picture for the same mesh, and `tint` is multiplied
  with all. Each different set of picture colors is one more picture on the card, and each look one more material for
  each of the model, whoever wears it.
- `Flash::new(Color::WHITE, 8)` turns the figure and what it holds into one color, less and less for 8 ticks.
- `build = { head = 0.8, legs = 1.2 }` changes the bones, see [Moving](../animation/Moving.md).
- `material` takes the place of everything, as before.

## How it works

- A compute pass, `figures`, writes positions, normals and tangents into vertex buffers before anything is
  drawn. So shadows, custom shaders, lamps and next passes see an ordinary mesh.
- Colours, texture coordinates and triangles are there once for all figures of a skin.
- Only what a camera or a shadow shows is bent, once for each picture, however many views it has.
- `Figure::bounds` follows the pose, from boxes around what each joint moves. Culling and the choice of lamps
  use it, unless the node has `bounds` of its own. These must then hold every pose.
- The shadow maps of lamps are kept between pictures. A new pose draws those again that see the figure.
- `figure.mesh().points(surface)` has the bent points on the processor, for rays and tests.
- A figure takes 40 bytes on the card for each vertex.
- Joints are blended linearly, up to four for a vertex. A vertex without any weight follows joint 0.

Apple M5 Pro, `cargo run --release -p agentengine-render --example figures -- measure`:

| | ms |
|---|---|
| bend 500 figures of 10,000 vertices, on the card | 2.0 |
| `Figure::pose` for these 500 | 0.1 |
| `Renderer::draw` with them, on the processor | 0.4 |
| load them once | 16, and 300 the very first time, with the pipelines |
| `models::skin` of the mannequin, 13,800 vertices | 0.2 |

A game with 100 characters of KayKit in 8 looks, all walking with feet that stay, 1920 x 1080: 1.1 ms for a tick,
0.13 ms to bend them and 4.5 ms for all solid surfaces on the card, 1.1 ms to record the picture.

`... --example figures -- library CLIPS.glb BODY.glb ..` compares clips for each with clips for all.
`... --example figures -- sheets <folder>` draws walks, blends, slopes and a crowd to look at.
