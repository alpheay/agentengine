# Roadmap

What a game engine is expected to have and this one does not. The order is by how many games need it.
Nothing here is promised or dated. What a crate leaves out is also in its own README, under its limits.

## First: what games run into soonest

- **Windows.** All of it is type checked there, but the newer crates (world, scene, physics, navigation,
  animation, sprites, particles, widgets, the command line) have only run on macOS. The same steps should
  give the same bits on both, and tests with fixed hashes wait to prove it.
- **Pictures.** Ambient occlusion, temporal or post-process antialiasing, decals, volumetric fog. Particles
  cast no shadows.
- **Sound.** Reverb, occlusion and Doppler in the mixer.
- **Compressed textures** (BC7, ASTC) from the cooker, and in models.
- **Localisation and accessibility:** string tables, screen readers, right-to-left text.
- **Input:** rumble and touch. A ready page where players change their keys: the calls for it are there.

## Then: what some kinds of games need

- Vehicles, soft bodies, cloth and water in the physics.
- Animation with more than four joints for a vertex, dual quaternions, motion matching.
- Hexagonal and isometric tile maps, compressed layers and Wang sets from Tiled, shaders of a game for sprites.
- Terrain with levels of detail, foliage, streaming of large worlds, occlusion culling.
- Scripting or mods in a sandbox.

## Later: reach

- Linux and Vulkan, then the web, then consoles and phones.
- Networking: transport, replication, prediction. The deterministic simulation is a good base.
- Global illumination, ray tracing, upscaling.
- A visual editor.
