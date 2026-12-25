# agentengine-assets

Turns source files into cooked files, loads those while the game runs, and brings
changed files into a running game. It knows nothing about the game.

## Cooking

`cook(&[Root], out) -> Result<Report>` brings the folder `out` up to date. The
binary does the same: `cargo run -p agentengine-assets --bin cook -- --out FOLDER
[--pack FILE] [[PREFIX=]FOLDER ...]`.

| Source | Asset |
| --- | --- |
| `.png` `.webp` `.jpg` `.svg` `.dds` | `Texture` |
| `.wav` `.qoa` `.ogg` | `Sound` |
| `.glb`, or `.gltf` with its `.bin` | `Model` |
| `.ttf` `.otf` | `Font` |
| `.npy`, and `.png` in the folder `heights` | `Numbers` |
| `.toml` `.json` `.tmj` `.tsj` | `Text`: scenes, sheets, maps and other data, so that they are in the pack |

An asset has the path of its source, extension included. `assets.toml` holds the exceptions: files to ignore,
mipmaps, alpha border, compression, loops, texture arrays and atlases. One in a folder further down counts for that
folder and wins there, so that a folder can be copied with it.

```toml
texture = [
  { files = ["color.webp", "orm.webp"], compress = "color" }, # BC7: a quarter of the memory, 38 to 50 dB
  { files = ["normal.webp"], compress = "normal" },           # BC5: the same, only red and green are kept
]
```

Compressed sides have to be divisible by 4. Where a graphics card cannot read blocks, they are unpacked. A picture
below a folder `skies` that is 1024 texels wide or more and twice as wide as high is compressed unless its rule says
`"none"`.

`out` holds `manifest.json`, `blobs/<hash>`, `state.json` and `lock`. The last two
belong to this computer. `write_pack(out, file)` joins the rest into one file
for players.

## Models

A model comes from Blender or any other tool that writes glTF 2.0: skins, animations, morph targets, metallic-roughness
materials, lights, embedded data and images, sparse and small numbers. `read_gltf(name, bytes, file)`
reads one without cooking.

- What has no place in the engine is a plain sentence in `Model::notes`. A fault is only what would make the picture
  wrong: a damaged file, compressed vertices, an extension the file requires.
- An image inside a file is the asset `robot.glb#name of the image`.
- Vertices keep their 4 strongest joints. Surfaces without normals become flat, as glTF demands. Tangents
  that are missing are computed by `Model::tangents_of`, not while cooking.
- Colours of materials and vertices are sRGB numbers here. Vertex colours stored as bytes are taken as they
  are, others are converted from linear. Every texture repeats, whatever its sampler says.
- `extras` add what glTF lacks: `id` and `visible` of a node, `lods` of a surface, `shader`, `color`, `glow`
  and `lens` of a material, `events` (`[{"time": 0.2, "name": "footstep"}]`) of an animation.
- New fields of `Model` are optional and not written when empty, so old files cook to the same content. A
  test compares it bit by bit.

## Loading

```rust
let assets = Assets::open("cooked")?; // while developing
let assets = Assets::open_pack("game.pack", memory)?; // for players
let hull = assets.load::<Model>("ships/kit.gltf"); // in the background
if let Some(model) = hull.get() { /* it is there */ }
let sheet = assets.get::<Texture>("ships/sheet.png")?; // now
```

An asset stays in memory while someone has its handle or its value, and all who ask for it share one. `memory` is a
small file in the player's folder. It says which pack was checked last, so that only a new one is checked.

## Changes while the game runs

```rust
let watcher = Watcher::start(assets.clone(), roots, out, repository, tables())?;
for change in watcher.poll() { /* `hull.version()` has grown, or see change.faults */ }
```

`tables()` are the `agentengine_core::Table`s of the game. A changed file goes straight to
its table, which takes it over if nothing is wrong with it. A problem is reported
once, and its end too.

## Invariants

- The same sources give the same bytes, whatever the folder, thread count or order. No absolute path or time is in a
  blob, the manifest or a pack. Only SVG drawing could differ between processor types, which has not been tested.
- A source at fault is reported on every run and keeps its last good version. A running game keeps the version it has.
- An array or atlas is published only with all its images, and a model only with all its images good. Every asset a
  manifest entry uses is in the manifest.
- One cook at a time writes to a folder, the others wait. Do not call `cook` from a job.
- `state.json` counts only for blobs that the manifest has too, so a cook that was interrupted is finished by the next.
  Damaged blobs are made again.
- Cleaning up removes only files with the names a cook gives, after an hour.
- A cooked file is checked when it is read. A damaged one is a `Fault`, never a panic.
- Any change to the code that decides the content of a blob cooks everything again. A new source file with such code
  must be added to `COOKER` in `cook.rs`.

## Tests

`cargo test -p agentengine-assets`. `tests/runtime.rs` uses small sources of its own.
