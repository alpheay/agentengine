# Roadmap

What a game engine is expected to have and this one does not. The order is by how many games need it.
Nothing here is promised or dated. What a crate leaves out is also in its own README, under its limits.

## First: what games run into soonest

- **Windows.** All of it is type checked for it, but the newer crates (world, scene, physics, navigation,
  land, animation, sprites, particles, widgets, the command line), tone, bloom, focus and air, and all pieces have
  only run on macOS. The same steps should give the same bits on both. [docs/Windows.md](docs/Windows.md) has the one
  command that proves it.
- **Pictures.** Mist and clouds of air that cast a shadow. Smoke and other particles can.
- **Ears and hands.** The sounds, the music and the feel of the pieces have been measured and played by bots, but
  nobody has listened to them or played with their own hands yet.
- **Sound.** Doppler in the mixer, and sound that comes through a door from its side.
- **Models.** Coarser versions of leaves, and of faces without smooth normals. Pictures in blocks for
  phones (ASTC), beside BC5 and BC7.
- **Localisation and accessibility:** string tables, screen readers, right-to-left text.
- **Input:** touch, and rumble on macOS. Texts of the ready page with keys in other languages.

## Then: what some kinds of games need

- Soft bodies, cloth and water in the physics. Four rays carry the cars of `move/car`.
- Animation with more than four joints for a vertex, dual quaternions, motion matching.
- Hexagonal and isometric tile maps, compressed layers and Wang sets from Tiled, shaders of a game for sprites.
- Streaming of large worlds, occlusion culling. Terrain with caves, and more than one square of 2 km.
- Scripting or mods in a sandbox.

## Later: reach

- Linux and Vulkan, then the web, then consoles and phones.
- Networking: transport, replication, prediction. The deterministic simulation is a good base.
- Light that goes from wall to wall while the walls move. `probes` works it out for what stands still, and the air and
  particles still take the light from everywhere. Ray tracing, upscaling.
- A visual editor.

Left out on purpose: smoothing over time. [Edges](crates/render/Edges.md) says why, and what is there instead.
