# FreeType for Agent Engine

Portions of this software are copyright © 2026 The FreeType Project
(www.freetype.org). All rights reserved.

The Rust FFI and MIT LICENSE are from freetype-sys 0.24.0 on crates.io.
The build script compiles the single-object modules from Godot 4.6.3
modules/freetype/SCsub. FreeType 2.14.3 includes its own HarfBuzz bridge
headers. The engine links the symbols through harfbuzz_rs. PNG, external
zlib and Brotli are unnecessary for our outline fonts.

Upstream archive https://download.savannah.gnu.org/releases/freetype/freetype-2.14.3.tar.xz
SHA-256 `36bc4f1cc413335368ee656c42afca65c5a3987e8768cc28cf11ba775e785a5f`

The freetype subdirectory contains unmodified headers and module sources
from the archive. See freetype/LICENSE.TXT and freetype/docs/FTL.TXT.
