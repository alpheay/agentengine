# Roadmap

What a game engine is expected to have and this one does not. The order is by how many games need it.
Nothing here is promised or dated.

## First: what keeps another game from starting

- **Agent command line.** The socket and the `Client` exist, but no program here uses them. Add
  `agentengine state|step|send|shot|record` for any game, and an MCP server on top.
- **Reflected state.** A derive that gives a struct `query`, `set`, the state hash and versioned saves,
  so that agents see a new field without extra code. Today each game writes `SimSide` by hand.
- **Physics.** Colliders, rigid bodies, a character controller, ray and shape casts, deterministic
  with the rest of the simulation.
- **Skeletal animation.** Skins, clips, blending and events from glTF. The loader refuses skins today.
- **Scene files.** A text format for scenes and prefabs that agents can write, diff and reload.
- **Project template.** One command that makes a small game with a window, a simulation and a test.

## Then: what most games need sooner or later

- Particles on the GPU.
- Interface widgets: layout, focus, lists, text fields, themes, all also with a gamepad.
- Navigation: meshes, grids, paths and avoidance.
- Shadows for more than one spotlight, and for point lights. More than 32 local lights.
- Ambient occlusion, temporal or post-process antialiasing, decals, volumetric fog.
- Reverb, occlusion and Doppler in the mixer.
- Sprites, sprite animation and tile maps.
- Compressed textures (BC7, ASTC) from the cooker.
- Localisation and accessibility: string tables, screen readers, right-to-left text.
- Structured logs and a profiler that agents can query.
- Rumble, touch, and bindings that players can change.

## Later: reach

- Linux and Vulkan, then the web, then consoles and phones.
- Networking: transport, replication, prediction. The deterministic simulation is a good base.
- An entity component system, if games ask for one. A game brings its own state today.
- Scripting or mods in a sandbox.
- Global illumination, occlusion culling, streaming of large worlds, ray tracing, upscaling.
- A visual editor.
