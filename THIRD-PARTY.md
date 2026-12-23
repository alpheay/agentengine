# Third-party material

| What | Where | Licence |
|---|---|---|
| Code and constants adapted from Godot Engine: maths, canvas, text, lighting, mixing | `crates/core`, `crates/canvas`, `crates/gpu/shaders`, `crates/audio`, `crates/platform`, `crates/render`, `crates/assets` | MIT, [text](crates/canvas/GODOT-LICENSE.txt) |
| FreeType 2.14.3 | `vendor/freetype-sys/freetype` | FreeType License, [text](vendor/freetype-sys/freetype/docs/FTL.TXT) |
| Rust bindings of freetype-sys 0.24.0 | `vendor/freetype-sys` | MIT, [text](vendor/freetype-sys/LICENSE) |
| Subset of DejaVu Sans, compiled into the canvas | `crates/canvas/assets` | Bitstream Vera and Arev, [text](crates/canvas/assets/DejaVu-LICENSE) |
| Inter, for tests and examples | `crates/canvas/fonts` | SIL Open Font License 1.1, [text](crates/canvas/fonts/inter-license.txt) |
| Space Grotesk, for tests and examples | `crates/canvas/fonts` | SIL Open Font License 1.1, [text](crates/canvas/fonts/space-grotesk-license.txt) |

A program that contains the engine also contains the crates in `Cargo.lock`. Ship the notices
of those as well. Portions of this software are copyright © 2026 The FreeType Project
(https://freetype.org). All rights reserved.
