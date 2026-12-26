# agentengine-render

A view on the render thread edits a CPU-only `Scene`. Keep the node handles between ticks. The renderer
owns all device resources. See the executable [examples in the tests](tests/scene.rs) for the public API.

```rust
use agentengine_core::{Color, Result, Vec3};
use agentengine_render::*;
params! { pub struct Ground("ground") {
    wetness: f32 = 0., tint: Color = Color::WHITE, detail: Texture = white,
}}
fn tile(scene: &mut Scene, parent: NodeId, mesh: Mesh) -> Result<NodeId> {
    let ground = Material::new(Ground::default());
    let id = scene.child(parent, Node::from(mesh).material(ground.clone()))?;
    scene[id].transform.origin = Vec3::UP;
    ground.edit(|p: &mut Ground| p.wetness = 0.25)?;
    Ok(id)
}
```

| Godot | Rust |
|---|---|
| Node3D | `let id = scene.add(Node::default())`, `scene.child(id, node)?` |
| MeshInstance3D | `scene.add(mesh)`, with `Mesh::single(surface)?` or `Mesh::new(surfaces)?` |
| MultiMeshInstance3D | `scene.add(MultiMesh::new(mesh, instances))`, visible count is `Option<usize>` |
| ShaderMaterial | `params!`, `Material::new(p)`, `set(p)?` or `edit(closure)?` |
| material_override | `scene[id].material_override = Some(m)`, then surface overrides, then mesh materials |
| next_pass | `m.next_pass = Some(next.into())` |
| render_priority | `m.priority` and `scene[id].priority` |
| layers | `scene[id].layers` intersected with `view.layers` |
| visibility_range_end | `scene[id].range = Some(Visibility { end, ..Default::default() })` |
| custom_aabb | `scene[id].bounds = Some(local_box)` |
| extra_cull_margin | `scene[id].extra_cull_margin` in metres |
| SubViewport | `let t = Texture::target(w,h)?`, `View::to(&t)?`, use a clone of t on a material |
| Label3D | Draw text on a canvas target, use its texture on a camera-facing quad |

Node transforms are local Transform3D. Parents contribute pose and visibility.
`scene.visit(mask, |id,node,pose| ...)` walks visible nodes in tree order.
Use `scene.world(id)` for hidden ones. Subtract `view.camera.origin` with
`pose.relative(eye)` before narrowing. `remove(id)` removes descendants.
Use `get` or `get_mut` for a handle that might no longer be live. Indexing
with a stale handle panics.

`Surface` positions and indices are local. Supply one value per vertex for
each nonempty attribute. Cloning Mesh or Texture shares immutable data.
Replace an image with a new texture to change its pixels. This costs a full upload.
`Instance` holds transform, colour and four custom numbers. A single
`Assembly` holds up to 200,000 parts. `set(i, Some(part))?` replaces or
appends at len, `set(i, None)?` leaves a vacant slot. Reuse vacant slots.

`View` uses vertical FOV in degrees or orthographic height in metres, a
world-space camera Pose and an Environment with sky, fog, ambient, sun,
optional shadows, fill and lens. +Z points to the sun. Use Light nodes for omni
and spot lights, and `Node::casts` for their shadows. [Lamps](Lamps.md) says how
many a picture can have. The default target is the window.

## Places

The scene renderer subtracts `View::origin()` from world poses before narrowing to floats.
Main, half-resolution and shadow passes share that origin. It stays at zero on each axis below
16,384 m and otherwise snaps to the nearest 1,024 m. Bring a world position into the scene with
`in_scene` before measuring a distance, and recover the place of a pattern with `in_world`.

## Shader contract

Use `shaders.load::<Ground>(folder)?` to compose ground.wgsl and check it
with naga, `load_many` for a list of them on all cores, or `register::<Ground>(source)?` for self-contained WGSL.
The first line begins with `//! pass=opaque`. Other passes are transparent,
sky, shadow, screen, post, compute and canvas. Optional space-separated
directives are listed below. Unknown or repeated keys fail loading.

- `blend=none|mix|add`, `cull=none|back|front`, `depth=write|read|none|prepass`
- `shadow=own|shared`, `reads=scene`, `size=half`, `early=half`, `black=name,name`
- `vertex=skip`, `lighting=unshaded`, `fog=off`, `shadows=off`,
  `diffuse=burley|lambert|lambert_wrap`, `specular=schlick_ggx|off`

[Godot render modes](RenderModes.md) lists what they replace. Write the vertex and lighting
math in WGSL. Reflect material parameters by name from the group 1 storage
array of Material and sampled textures. Binding numbers and field order may
vary. Use f32, i32, u32, bool (stored as u32), Vec2/3/4, Color (vec4f),
Basis (mat3x3f), Transform3D (mat4x4f), arrays and Texture. Copy defaults
from the corresponding Godot shader. White and black adapt to texture shape.
Cloned materials share parameter edits. Priority and next pass are per use.
Declare up to three variants on consecutive lines immediately after the pass.
For example `//! variant=DRY wetness=0 tint.w=1` needs
`override DRY: bool = false;`. The loader checks names, components and values.
The first matching variant wins, otherwise use the general pipeline.
Use `//! define=CUT_AWAY weld_plane` for a Godot `#define`.
Declare `override CUT_AWAY: bool = false;` and include the optional
fields in the WGSL Material. Providing all named parameters selects this
pipeline, even when performance variants are off. Omit them in ordinary
materials. A shader can have three variant and define lines in total.

Pass position, normal, UV and a flat part id between shader stages. Read everything else in the
fragment shader. Measure again after adding interpolated values. See [assembly passes](Instances.md).
Run `cargo test -p agentengine-render` or just `cargo test -p agentengine-render --test scene` without a graphics card.

See [Drawing](Drawing.md) for Renderer, targets, views and readback, [Models and figures](Figures.md), [Edges](Edges.md),
[Tone](Tone.md) for light above white, [Bloom](Bloom.md), [Focus](Focus.md), [Air](Air.md), [Probes](Probes.md).
