# agentengine-render

`instances::Renderer::new(&gpu, formats, &meshes, &materials, reload_dir)?`
builds pipelines, explicit layouts, samplers, material tables and shared
geometry once at load. Startup uses embedded WGSL. Only `reload(&gpu)` reads
the shader folder. Existing assemblies keep their bindings. Each mesh uses
global triangle indices and descending minimum pixel sizes ending at zero.
The material table holds eight parameter records and eight 16×16 R8 layers.

`Instances::new(&gpu, &renderer, &parts)?` makes one editable assembly.
Part transforms are local, with xyzw rotations, nonzero scale, conservative
scaled bounding radius, linear RGBA8 paint and damage in [0,1].
`update(index, Some(part))` replaces a slot or appends at the end.
`update(index, None)` leaves a hole. Each edit queues a 64-byte write for
the next prepare. Mesh changes also rebuild the small indirect draw template.
Buffer growth copies prior data on the GPU. Submit edits in recording order.

## Drawing into a shared frame

1. Use `View::relative(ship, rotation, eye, camera, sun)`. Positions are f64
   world coordinates, bases have right, up and back columns, and sun points
   towards the light. The view subtracts positions before narrowing and
   rotates into ship space. Set near, far, projection scales sx and sy, and
   focal length in pixels. The perspective projection uses reversed Z.
2. Add any number of orthographic lights with positive split distances,
   nearest first. Set sx and sy to inverse half-extents, focal to texels per
   metre, atlas to normalized [x,y,width,height], normal_bias in metres and
   bias in reversed depth units. All cameras use those lights.
3. Call `ship.prepare(&gpu, &renderer, &mut graph, &views, &atlas)?` per
   assembly before opening passes. Each view gets a separate frame buffer,
   visibility bins and indirect draw commands. Keep the returned Prepared.
4. Set each shadow viewport and scissor, then call
   `prepared.draw(&mut pass, index, Set::Shadow)?` for each assembly.
   Draw `Set::Opaque` for the camera in the solid pass and `Set::Blended`
   later with depth writes off. Blended parts use mesh order without
   per-pixel sorting. The caller owns attachments, clears, stores and MSAA.
   Defaults are RGBA16Float, Depth32Float, 4× MSAA, Depth16Unorm shadows.
   Set color to Rgb10a2Unorm for encoded sRGB output. Clear depth to zero.

View mode 0 draws all parts. Mode 1 adds frustum tests, 2 adds per-part LOD,
and 3 rejects enclosed cells too. Mark only fully covered opaque cells and
recompute their neighbours on edits. Mode 2 suits an open hull.
Pass position, normal, UV and a flat part id from vertex to pixel shader.
Read everything else from the part buffer in the pixel shader.

## Example

`cargo run --release -p agentengine-render --example ship` draws a ship of 124,005
parts, writes two pictures and prints the frame times. Append `-- --quick` for the
pictures alone.
