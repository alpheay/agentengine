# Third-party material

| What | Where | Licence |
|---|---|---|
| Code and constants adapted from Godot Engine: maths, canvas, text, lighting, mixing | `crates/core`, `crates/canvas`, `crates/gpu/shaders`, `crates/audio`, `crates/platform`, `crates/render`, `crates/assets` | MIT, [text](crates/canvas/GODOT-LICENSE.txt) |
| FreeType 2.14.3 | `vendor/freetype-sys/freetype` | FreeType License, [text](vendor/freetype-sys/freetype/docs/FTL.TXT) |
| Rust bindings of freetype-sys 0.24.0 | `vendor/freetype-sys` | MIT, [text](vendor/freetype-sys/LICENSE) |
| Subset of DejaVu Sans, compiled into the canvas | `crates/canvas/assets` | Bitstream Vera and Arev, [text](crates/canvas/assets/DejaVu-LICENSE) |
| Inter, the text of interfaces and worlds, compiled into every game that uses them | `crates/canvas/fonts` | SIL Open Font License 1.1, [text](crates/canvas/fonts/inter-license.txt) |
| Space Grotesk, the titles of interfaces, compiled in too | `crates/canvas/fonts` | SIL Open Font License 1.1, [text](crates/canvas/fonts/space-grotesk-license.txt) |

Everything else that is built in, such as the mannequin, textures, tiles, sounds and effects, was made for this
engine and has its licence.

A program that contains the engine also contains crates from `Cargo.lock`. Ship the notices of all of them:
`cargo run -- --export dist` writes them into `NOTICES.txt`, next to the files of the game.

Portions of this software are copyright © 2026 The FreeType Project (https://freetype.org). All rights reserved.
