# Drawing

```rust,ignore
let mut renderer = Renderer::new(&gpu, shader_folder, Quality::default())?;
renderer.load(&gpu, &scene, &view)?;
renderer.finish_loading();
let (frame, stats) = renderer.draw(&gpu, &mut graph, &scene, &view)?;
```

Call `load` for each scene and quality at the loading screen. After
`finish_loading`, an undeclared pipeline is a Fault. Set `view.time` in
seconds. `draw` submits a graph. For several cameras or scenes use
`renderer.record(&gpu, &mut graph, &scene, &view)?` for each, then
`graph.submit(&gpu)?`. Call `graph.begin(&gpu)` after abandoning a graph.
A view can read the texture of a previous view in the same submission.

`renderer.texture(&gpu, &texture)?` returns a wgpu texture, including the
one to give to CanvasPass::image or to draw a page into. View targets are
RGBA8 with a single layer and one sample after resolving. Window views
use `resize(width,height)` and `set_quality(quality)`. Present the last
`output()?` by blitting to an unorm surface. `read_back(&gpu)?` waits for
the last submitted picture and returns tightly packed RGBA8 bytes.

`record_with(.., &mut guest)` lets something else, such as particles, draw inside the scene: a `Guest` is sorted
with the transparent objects and sees their light, fog and depth. `Renderer::guest_layouts` has the bind groups.
With `Environment::guest_shadows` it also casts shadows that let a part of the light through: `Guest::casters` says where,
and `Guest::cast` draws into the maps of `include/smoke_map.wgsl` for each light in `Sight::lights`.

A shader with `size=half` is drawn into a picture of half the size, which is then enlarged along the edges of the
scene. It can bring entry points of its own for the two steps: `fs_half` draws the small picture, and `fs_over`
finds it as `scene_color_texture`. `fs` stays the one that works in place, for `Quality::exact` and for scenes with
two such materials. `contact.wgsl` is an example.

`lit()`, `soft_lit()` and `unlit()` end in `surface_exit` of `include/exit.wgsl`, also in the shaders of a game. A shader
that goes on with the color takes `lit_surface()`, `soft_surface(glow)` or `unlit_surface()`, changes that and gives it
to `surface_exit` itself, as `water.wgsl` does.

`Passes::take(&gpu, &renderer, &view, asked)` draws the last picture once more and gives the numbers behind it: albedo,
normals, roughness, metal, occlusion, light, distance, layers and triangles for each pixel. `light` is what arrives as on
a white surface. It makes pipelines of its own from the same shaders, with `SURFACE_PASS` set, on the first call. Whoever
does not call it has none of them. `Values::silent` names the shaders that do not end in `surface_exit`, or that change
the color that it gives. An alpha of their own is fine: `vec4f(surface_exit(s).rgb, alpha)`. What decides on it by how
bright the surface is asks `surface_held(s)`, which is always that of the picture, as `soft_glass.wgsl` does.

Metal mirrors a cube of the sky with 32 texels a side, made anew for each picture. `Environment::reflection_size` asks
for a larger one with more levels, which is made only when the material of the sky changes. `Fog::around` and
`Environment::ambient_along` give haze and soft light that are not the same on all sides, with pipelines of their own:
load such a view too. Textures can keep the blocks of `Format::Bc3`, `Bc5` and `Bc7`, with sides divisible by 4.

## Changing a live view

Use `scene[id]` or `get_mut` to change a node. Motion uploads the draw
table. Compute composes moving nodes from the persistent local transforms.
An ordinary material edit writes one row. Each draw binds its own row as
`materials[MATERIAL]`, which is always index 0. The compiler then works out
once per draw what depends only on the material, instead of for each pixel.
Do not index the array with a value from the vertex. A shader with `lighting.wgsl`
gets a second pipeline without lamps, for objects that only the sun and the
fill light reach. Switching textures or a shader
variant, changing instance counts and changing the tree rebuild the draw
list. A MultiMesh edit writes changed runs and updates the union of active
instance bounds unless the node supplies explicit bounds. Assemblies retain GPU transforms
and bounds across unrelated edits. A part replacement writes its slot and
changes the slot lists when a part changes meshes. Each assembly has independent source
buffers. Hiding a ship keeps them resident, and growing a ship reallocates
only its own buffers. Unchanged meshes keep their vertex and index buffers.
Each scene, target and layer mask has its own view resources. Calling
`load` retains them until the scene is dropped. Other views expire after
60 unused recordings.

After `finish_loading`, a plain mesh of at least 64 KiB is prepared on a
worker. The old mesh on that node stays visible until the replacement is
ready. A new node appears once uploaded. A recorded view admits up to
2 MiB of fresh plain meshes, or one larger mesh, using the uncompressed
size with both index lists. At most 16 meshes wait on workers. Use
`load` before play for assemblies, MultiMeshes and textures. Their first
uploads are synchronous. `mesh_bytes()` counts allocated geometry buffers,
excluding driver overhead and resources held only by in-flight commands.

The only lamp with a shadow, if it is a `Spot { shadow: true, .. }` without
`Node::casts`, uses a dedicated 1024² depth map. All others share an atlas, see
[Lamps](Lamps.md). The directional light uses a separate two-split atlas. Without
an atlas and with room for up to 32 lamps, an object has the first eight omni and
the first eight spot lights that reach it.

Assemblies need `INDIRECT_FIRST_INSTANCE`. The compute passes test bounds,
select up to four levels of detail and compact in stable slot order for
each surface and level. Statistics exclude indirect primitives until
`assembly_triangles(&gpu)?` reads the camera, near and far counts after
submission. Use `reload` to replace a shader set after editing WGSL.

Use `preload(&gpu, &shaders)` for a registry without a scene. Each shader
and sample count can be reused across scenes. An uppercase WGSL override
matching a parameter specializes a pipeline per value tuple at load.
The constants of the engine's own includes, such as `AIR`, match none.
The default must read the material row for unseen values in play. Use
ordinary row reads for animated parameters. `pipeline_count()` counts
loaded render and compute stages, including general fallbacks.

A background alpha below one selects an RGBA8 scene target, preserving
eight bits of coverage through MSAA, the lens and readback. Opaque views
use RGB10A2. With `Range::Scene` they hold light instead, see [Tone](Tone.md).
Load both modes before play if the view switches between them.
Use a transparent black clear for icons. The sky still covers its pixels.
The view texture and `read_back` return premultiplied RGB. When using
straight-alpha blending (including the current canvas), divide RGB by
nonzero alpha once before compositing to avoid dark edges.

Only the first opaque pass casts a shadow. Shadows honor the material's
cull mode unless the node requests both sides. Directional masks affect
lighting and sun casters. Range margins use hysteresis. A hidden object
enters at the inner edge and leaves at the outer edge. The renderer rejects
`depth=prepass` at load until it has an alpha-tested depth stage.

## Numbers on the card

Normals, tangents, vertex colors, and the colors and custom data of instances
are cut to fewer bits, not rounded, bit for bit like Godot. Pass them as they
are. A normal or tangent read back from 16 bits keeps its direction, where
Godot would move it a step if a script stored it again.

A node's normals turn by the inverse transpose of its transform. The copies of a
MultiMesh or an Assembly turn theirs by their plain matrix like in Godot, also
when squeezed. Set `Node::upright_normals` where they stand for Godot's nodes.
