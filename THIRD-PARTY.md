# Third-party material

| What | Where | Licence |
|---|---|---|
| Code and constants adapted from Godot Engine: maths, canvas, text, lighting, mixing | `crates/core`, `crates/canvas`, `crates/gpu/shaders`, `crates/audio`, `crates/platform`, `crates/render`, `crates/assets` | MIT, [text](crates/canvas/GODOT-LICENSE.txt) |
| [Minimal AgX](https://iolite-engine.com/blog_posts/minimal_agx_implementation) by Benjamin Wrensch, a fit of [AgX](https://github.com/sobotka/AgX) by Troy Sobotka | `crates/gpu/shaders/include/tone.wgsl` | MIT, [text](crates/gpu/AGX-LICENSE.txt) |
| [Khronos PBR Neutral Tone Mapper](https://github.com/KhronosGroup/ToneMapping). Changed: written in WGSL, the step that takes away 4 % is left out | `crates/gpu/shaders/include/tone.wgsl` | Apache 2.0, [text](LICENSE-APACHE) |
| FreeType 2.14.3 | `vendor/freetype-sys/freetype` | FreeType License, [text](vendor/freetype-sys/freetype/docs/FTL.TXT) |
| Rust bindings of freetype-sys 0.24.0 | `vendor/freetype-sys` | MIT, [text](vendor/freetype-sys/LICENSE) |
| Subset of DejaVu Sans, compiled into the canvas | `crates/canvas/assets` | Bitstream Vera and Arev, [text](crates/canvas/assets/DejaVu-LICENSE) |
| Inter, the text of interfaces and worlds, compiled into every game that uses them | `crates/canvas/fonts` | SIL Open Font License 1.1, [text](crates/canvas/fonts/inter-license.txt) |
| Space Grotesk, the titles of interfaces, compiled in too | `crates/canvas/fonts` | SIL Open Font License 1.1, [text](crates/canvas/fonts/space-grotesk-license.txt) |

Everything else that is built in, such as the mannequin, textures, tiles, sounds and effects, was made for this
engine and has its licence.

A program that contains the engine also contains crates from `Cargo.lock`. Ship the notices of all of them:
`cargo run -- --export dist` writes them into `NOTICES.txt`, next to the files of the game.

## In the finished pieces

The folder `kits` is in no crate, and a program that takes nothing from it contains none of this. All files of others there
are CC0 1.0: their authors gave up all rights and ask for nothing, and are named with thanks. A game that takes a piece gets
the same lines in its `CREDITS.md`. Tallbeard Studios add a wish that does not bind: no use of the music for NFTs or for
training a machine, and no sale of it unchanged. Kay Lousberg asks not to sell unchanged copies or to claim them as one's own.

<!-- <kits> `cargo run -p kits -- --third-party` writes these lines. -->

**0x72 (Robert Norenberg)**

- [16x16 DungeonTileset II](https://0x72.itch.io/dungeontileset-ii), CC0-1.0, read on 2026-12-24
  - flat/dungeon: `sprites/dungeon`. Changed: walls sorted for the engine and cut into halves, shadows on the floor, water, lava, slime, fires, clouds and trails drawn, clips made, packed without empty cells

**Albert Murillo**

- [Ambiente Sonoro Paseo Colon](https://archive.org/details/ambiente-sonoro-paseo-colon), CC0-1.0, read on 2026-12-24
  - sound/ambience: `sounds/ambience`. Changed: a part of it, cut to a loop
- [Pub Londinenc](https://archive.org/details/pub-londinenc), CC0-1.0, read on 2026-12-24
  - sound/ambience: `sounds/ambience`. Changed: a part without a word that can be understood, laid over itself, cut to a loop

**Amal Kumar**

- [Clay Roof Tiles 02](https://polyhaven.com/a/clay_roof_tiles_02), CC0-1.0, read on 2026-12-24
  - material/building: `textures/roof-clay/`. Changed: evened, painted, 512 texels

**ambientCG**

- [Asphalt031](https://ambientcg.com/a/Asphalt031), CC0-1.0, read on 2026-12-24
  - material/building: `textures/asphalt/`. Changed: evened, painted, 512 texels
- [Carpet012](https://ambientcg.com/a/Carpet012), CC0-1.0, read on 2026-12-24
  - material/floor: `textures/carpet/`. Changed: evened, painted, 512 texels
- [Carpet016](https://ambientcg.com/a/Carpet016), CC0-1.0, read on 2026-12-24
  - material/floor: `textures/carpet-light/`. Changed: evened, painted, 512 texels
- [DiamondPlate008C](https://ambientcg.com/a/DiamondPlate008C), CC0-1.0, read on 2026-12-24
  - material/metal: `textures/metal-tread/`. Changed: evened, painted, 512 texels
- [Grass004](https://ambientcg.com/a/Grass004), CC0-1.0, read on 2026-12-24
  - material/ground: `textures/grass/`. Changed: evened, painted, 512 texels
- [Grass005](https://ambientcg.com/a/Grass005), CC0-1.0, read on 2026-12-24
  - material/ground: `textures/lawn/`. Changed: evened, painted, 512 texels
- [Ground037](https://ambientcg.com/a/Ground037), CC0-1.0, read on 2026-12-24
  - material/ground: `textures/meadow/`. Changed: evened, painted, 512 texels
- [Ground080](https://ambientcg.com/a/Ground080), CC0-1.0, read on 2026-12-24
  - material/ground: `textures/sand/`. Changed: evened, painted, 512 texels
- [MetalPlates013](https://ambientcg.com/a/MetalPlates013), CC0-1.0, read on 2026-12-24
  - material/metal: `textures/metal-worn/`. Changed: evened, painted, 512 texels
- [Plaster003](https://ambientcg.com/a/Plaster003), CC0-1.0, read on 2026-12-24
  - material/building: `textures/plaster/`. Changed: evened, painted, 512 texels
- [Rock030](https://ambientcg.com/a/Rock030), CC0-1.0, read on 2026-12-24
  - material/stone: `textures/rock/`. Changed: evened, painted, 512 texels
- [Rocks011](https://ambientcg.com/a/Rocks011), CC0-1.0, read on 2026-12-24
  - material/stone: `textures/cliff/`. Changed: evened, painted, 512 texels
- [RoofingTiles013A](https://ambientcg.com/a/RoofingTiles013A), CC0-1.0, read on 2026-12-24
  - material/building: `textures/roof-slate/`. Changed: evened, painted, 512 texels
- [Snow010A](https://ambientcg.com/a/Snow010A), CC0-1.0, read on 2026-12-24
  - material/ground: `textures/snow/`. Changed: evened, painted, 512 texels
- [Tiles074](https://ambientcg.com/a/Tiles074), CC0-1.0, read on 2026-12-24
  - material/floor: `textures/checker/`. Changed: evened, painted, 512 texels

**ansimuz (Luis Zuno)**

- [Sunny Land](https://ansimuz.itch.io/sunny-land-pixel-game-art), CC0-1.0, read on 2026-12-24
  - flat/pixel-platformer: `sprites/pixel`. Changed: sky, jungle and door in the colours of the night, packed without empty cells, corners made for the ground, roots, stones and bones drawn into it, water drawn in the colours of its sea, figures mirrored, enemies with a light edge, another flash for what is taken

**Chequered Ink**

- [400 Sounds Pack](https://ci.itch.io/400-sounds-pack), CC0-1.0, read on 2026-12-24
  - music/explore: `music/explore-found.ogg`, `music/explore-won.ogg`, `music/explore-lost.ogg`. Changed: the stingers: brought to the notes of the piece, cut, quieter
  - music/fight: `music/fight-found.ogg`, `music/fight-won.ogg`, `music/fight-lost.ogg`. Changed: the stingers: brought to the notes of the piece, cut, quieter
  - music/horror: `music/horror-found.ogg`, `music/horror-won.ogg`, `music/horror-lost.ogg`, `music/horror-shock.ogg`. Changed: the stingers: brought to the notes of the piece, cut, quieter
  - music/menu: `music/menu-found.ogg`, `music/menu-won.ogg`, `music/menu-lost.ogg`. Changed: the stingers: brought to the notes of the piece, cut, quieter
  - music/platformer: `music/platformer-found.ogg`, `music/platformer-won.ogg`, `music/platformer-lost.ogg`. Changed: the stingers: brought to the notes of the piece, cut, quieter
  - music/puzzle: `music/puzzle-found.ogg`, `music/puzzle-won.ogg`, `music/puzzle-lost.ogg`. Changed: the stingers: brought to the notes of the piece, cut, quieter
  - music/race: `music/race-found.ogg`, `music/race-won.ogg`, `music/race-lost.ogg`. Changed: the stingers: brought to the notes of the piece, cut, quieter
  - music/victory: `music/victory-won.ogg`. Changed: the stingers: brought to the notes of the piece, cut, quieter
  - sound/ambience: `sounds/ambience`. Changed: cut to loops without a seam or to single sounds, cleaned, brought to one loudness. `art/make.py` names the take behind each file
  - sound/combat: `sounds/combat`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file
  - sound/engines: `sounds/engines`. Changed: cut to loops without a seam, higher and lower turns made from them, brought to one loudness. `art/make.py` names the take behind each file
  - sound/shots: `sounds/shots`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file
  - sound/steps: `sounds/steps`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file
  - sound/ui: `sounds/ui`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file
  - sound/world: `sounds/world`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file

**Dario Barresi, Charlotte Baglioni**

- [Laminate Floor 03](https://polyhaven.com/a/laminate_floor_03), CC0-1.0, read on 2026-12-24
  - material/floor: `textures/wood-floor/`. Changed: evened, painted, 512 texels

**Dimitrios Savva**

- [Pine Bark](https://polyhaven.com/a/pine_bark), CC0-1.0, read on 2026-12-24
  - material/ground: `textures/bark/`. Changed: evened, painted, 512 texels

**Dimitrios Savva, Rico Cilliers**

- [Concrete Floor Worn 001](https://polyhaven.com/a/concrete_floor_worn_001), CC0-1.0, read on 2026-12-24
  - material/floor: `textures/concrete-floor/`. Changed: evened, painted, 512 texels
- [Rust Coarse 01](https://polyhaven.com/a/rust_coarse_01), CC0-1.0, read on 2026-12-24
  - material/metal: `textures/rust/`. Changed: evened, painted, 512 texels

**dumivid**

- [Mechanized Magic: 2D Vector Fantasy Robot Cards Pack](https://dumivid.itch.io/mechanized-magic-2d-vector-fantasy-robot-cards-pack), CC0-1.0, read on 2026-12-24
  - flat/cards: `sprites/cards`. Changed: chosen parts made small and packed, the ribbon straightened, two more colours

**Greg Zaal**

- [Kloofendal Overcast (Pure Sky)](https://polyhaven.com/a/kloofendal_overcast_puresky), CC0-1.0, read on 2026-12-24
  - light/overcast: `skies/overcast.jpg`. Changed: brightness and colors, 2048 texels, JPEG

**Greg Zaal, Dimitrios Savva, Jarod Guest**

- [Belfast Sunset (Pure Sky)](https://polyhaven.com/a/belfast_sunset_puresky), CC0-1.0, read on 2026-12-24
  - light/sunset: `skies/sunset.jpg`. Changed: brightness and colors, 2048 texels, JPEG

**Greg Zaal, Jarod Guest**

- [Kloofendal 48d Partly Cloudy (Pure Sky)](https://polyhaven.com/a/kloofendal_48d_partly_cloudy_puresky), CC0-1.0, read on 2026-12-24
  - light/day: `skies/day.jpg`. Changed: brightness and colors, 2048 texels, JPEG
- [Kloppenheim 02 (Pure Sky)](https://polyhaven.com/a/kloppenheim_02_puresky), CC0-1.0, read on 2026-12-24
  - light/night: `skies/night.jpg`. Changed: brightness and colors, brighter stars, JPEG
- [Kloppenheim 06 (Pure Sky)](https://polyhaven.com/a/kloppenheim_06_puresky), CC0-1.0, read on 2026-12-24
  - light/golden: `skies/golden.jpg`. Changed: brightness and colors, 2048 texels, JPEG
- [Qwantani Noon (Pure Sky)](https://polyhaven.com/a/qwantani_noon_puresky), CC0-1.0, read on 2026-12-24
  - light/noon: `skies/noon.jpg`. Changed: brightness and colors, 2048 texels, JPEG

**Halfwits & Failed Crits**

- [SFX Pack - Rolling Dice](https://halfwitsfailedcrits.itch.io/sfx-pack-rolling-dice), CC0-1.0, read on 2026-12-24
  - sound/world: `sounds/world`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file

**Isa Lousberg**

- [Tiny Treats Fun Playground](https://tinytreats.itch.io/fun-playground), CC0-1.0, read on 2026-12-24
  - level/nature: `models/nature/poplar.glb`, `models/nature/poplar-small.glb`, `models/nature/picnic-table.glb`. Changed: other sizes and colours, one shared picture
- [Tiny Treats Pretty Park](https://tinytreats.itch.io/pretty-park), CC0-1.0, read on 2026-12-24
  - level/nature: `models/nature/beech.glb`, `models/nature/beech-small.glb`, `models/nature/hedge.glb`, `models/nature/hedge-long.glb`, `models/nature/hedge-corner.glb`, `models/nature/bench.glb`, `models/nature/lamp.glb`, `models/nature/fountain.glb`. Changed: other sizes and colours, one shared picture

**Jan Burghardt**

- [Brick Wall 006](https://polyhaven.com/a/brick_wall_006), CC0-1.0, read on 2026-12-24
  - material/building: `textures/brick-old/`. Changed: evened, painted, 512 texels

**Jenelle van Heerden, Dimitrios Savva**

- [Gravel Floor 02](https://polyhaven.com/a/gravel_floor_02), CC0-1.0, read on 2026-12-24
  - material/ground: `textures/gravel/`. Changed: evened, painted, 512 texels

**Jenelle van Heerden, Sergej Majboroda**

- [Herringbone Parquet](https://polyhaven.com/a/herringbone_parquet), CC0-1.0, read on 2026-12-24
  - material/floor: `textures/parquet/`. Changed: evened, painted, 512 texels

**Kay Lousberg**

- [KayKit : Furniture Bits](https://kaylousberg.itch.io/furniture-bits), CC0-1.0, read on 2026-12-24
  - level/home: `models/home/armchair.glb`, `models/home/bed-double.glb`, `models/home/bed.glb`, `models/home/book.glb`, `models/home/books.glb`, `models/home/cabinet-small.glb`, `models/home/cabinet.glb`, `models/home/cactus-small.glb`, `models/home/cactus.glb`, `models/home/chair-wood.glb`, `models/home/chair.glb`, `models/home/lamp-shade.glb`, `models/home/lamp-small-shade.glb`, `models/home/lamp-small.glb`, `models/home/lamp.glb`, `models/home/photo.glb`, `models/home/picture-high.glb`, `models/home/picture-small.glb`, `models/home/picture.glb`, `models/home/pillow.glb`, `models/home/rug-oval.glb`, `models/home/rug.glb`, `models/home/shelf-small.glb`, `models/home/shelf.glb`, `models/home/sofa.glb`, `models/home/stool.glb`, `models/home/table-long.glb`, `models/home/table-low.glb`, `models/home/table-small.glb`, `models/home/table.glb`. Changed: in metres, looking to -Z, in the colours of this set. `art/make.py` does it
- [KayKit : Restaurant Bits](https://kaylousberg.itch.io/restaurant-bits), CC0-1.0, read on 2026-12-24
  - level/home: `models/home/board.glb`, `models/home/bowl.glb`, `models/home/bun.glb`, `models/home/burger.glb`, `models/home/carrot.glb`, `models/home/cheese.glb`, `models/home/counter-corner.glb`, `models/home/counter.glb`, `models/home/crate-buns.glb`, `models/home/crate-carrots.glb`, `models/home/crate-tomatoes.glb`, `models/home/crate.glb`, `models/home/cupboard.glb`, `models/home/dinner.glb`, `models/home/dishes.glb`, `models/home/fridge-door.glb`, `models/home/fridge.glb`, `models/home/hood.glb`, `models/home/jars.glb`, `models/home/oven-door.glb`, `models/home/oven.glb`, `models/home/pan.glb`, `models/home/plate.glb`, `models/home/pot.glb`, `models/home/sauces.glb`, `models/home/sink.glb`, `models/home/stew.glb`, `models/home/stool-round.glb`, `models/home/stove.glb`, `models/home/table-round.glb`, `models/home/tomato.glb`, `models/home/towels.glb`. Changed: in metres, looking to -Z, in the colours of this set; dishes and food are smaller, and doors are parts of their own. `art/make.py` does it
- [KayKit Adventurers 2.0](https://kaylousberg.itch.io/kaykit-adventurers), CC0-1.0, read on 2026-12-24
  - character/astronaut: `models`. Changed: the knight without cloak and helmet, and four heads, turned to -Z, scaled to 0.8, fewer bones, no clips, pictures of 128 texels
  - character/barbarian: `models`. Changed: turned to -Z, scaled to 0.8, one mesh, fewer bones, no clips, a picture of 256 texels; hats and eyes are files of their own
  - character/hands: `models/hands`. Changed: the arms alone, turned to -Z, scaled to 0.8, a picture of 128 texels
  - character/knight: `models`. Changed: turned to -Z, scaled to 0.8, one mesh, fewer bones, no clips, a picture of 256 texels; hats and eyes are files of their own
  - character/mage: `models`. Changed: turned to -Z, scaled to 0.8, one mesh, fewer bones, no clips, a picture of 256 texels; hats and eyes are files of their own
  - character/ranger: `models`. Changed: turned to -Z, scaled to 0.8, one mesh, fewer bones, no clips, a picture of 256 texels; hats and eyes are files of their own
  - character/rogue: `models`. Changed: turned to -Z, scaled to 0.8, one mesh, fewer bones, no clips, a picture of 256 texels; hats and eyes are files of their own
  - prop/items: `models/wear/fur-hat.glb`, `models/wear/helmet.glb`, `models/wear/wizard-hat.glb`. Changed: files of their own, scaled to 0.8, a picture of 256 texels
  - prop/tools: `models/tools/mug.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
  - weapon/blades: `models/blades/sword.glb`, `models/blades/greatsword.glb`, `models/blades/dagger.glb`, `models/blades/axe.glb`, `models/blades/battle-axe.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
  - weapon/bows: `models/bows/bow.glb`, `models/bows/crossbow.glb`, `models/bows/heavy-crossbow.glb`, `models/bows/arrow.glb`, `models/bows/bolt.glb`, `models/bows/arrows.glb`, `models/bows/quiver.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
  - weapon/shields: `models/shields/round.glb`, `models/shields/wooden.glb`, `models/shields/heater.glb`, `models/shields/spikes.glb`, `models/shields/tower.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
  - weapon/staffs: `models/staffs/staff.glb`, `models/staffs/staff-gem.glb`, `models/staffs/wand.glb`, `models/staffs/book.glb`, `models/staffs/open-book.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
- [KayKit Character Animations 1.1](https://kaylousberg.itch.io/kaykit-character-animations), CC0-1.0, read on 2026-12-24
  - animation/person: `animations/person.glb`, `models/dummy.glb`. Changed: other names, turned to -Z, scaled to 0.8, blows that come sooner, walks to the side, fewer keys
- [KayKit Dungeon Pack 1.1](https://kaylousberg.itch.io/kaykit-dungeon-pack), CC0-1.0, read on 2026-12-24
  - level/dungeon: `models/dungeon`, `textures/dungeon.webp`. Changed: 0.75 of its size, turned to look to -Z, doors, lids and spikes apart from their frames, one shared picture
  - prop/treasure: `models/treasure/chest.glb`, `models/treasure/key.glb`, `models/treasure/keyring.glb`. Changed: scaled for the persons, one mesh, a picture of 128 texels; the chest has five movements
- [KayKit Fantasy Weapons Bits 1.0](https://kaylousberg.itch.io/fantasy-weapons-bits), CC0-1.0, read on 2026-12-24
  - weapon/blades: `models/blades/wooden-sword.glb`, `models/blades/longsword.glb`, `models/blades/katana.glb`, `models/blades/rapier.glb`, `models/blades/giant-sword.glb`, `models/blades/stiletto.glb`, `models/blades/war-hammer.glb`, `models/blades/mace.glb`, `models/blades/club.glb`, `models/blades/spear.glb`, `models/blades/halberd.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
  - weapon/bows: `models/bows/longbow.glb`, `models/bows/horn-bow.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
  - weapon/shields: `models/shields/buckler.glb`, `models/shields/kite.glb`, `models/shields/wall.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
  - weapon/staffs: `models/staffs/crystal-staff.glb`, `models/staffs/crystal-staff-gem.glb`, `models/staffs/quarterstaff.glb`, `models/staffs/crystal-wand.glb`, `models/staffs/crystal-wand-gem.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
- [KayKit Forest Nature Pack](https://kaylousberg.itch.io/kaykit-forest), CC0-1.0, read on 2026-12-24
  - level/nature: `models/nature/oak.glb`, `models/nature/oak-small.glb`, `models/nature/oak-big.glb`, `models/nature/acacia.glb`, `models/nature/acacia-small.glb`, `models/nature/acacia-big.glb`, `models/nature/bush.glb`, `models/nature/bush-small.glb`, `models/nature/bush-big.glb`, `models/nature/bush-flat.glb`, `models/nature/bush-berries.glb`, `models/nature/stone.glb`, `models/nature/rock.glb`, `models/nature/rock-tall.glb`, `models/nature/boulder.glb`, `models/nature/boulder-big.glb`, `models/nature/crag.glb`, `models/nature/crag-tall.glb`, `models/nature/crag-wide.glb`. Changed: other sizes and colours, one shared picture
- [KayKit Halloween Bits](https://kaylousberg.itch.io/halloween-bits), CC0-1.0, read on 2026-12-24
  - level/nature: `models/nature/pine.glb`, `models/nature/pine-small.glb`, `models/nature/pine-big.glb`, `models/nature/dead-tree.glb`, `models/nature/dead-tree-small.glb`, `models/nature/dead-tree-big.glb`, `models/nature/path-1.glb`, `models/nature/path-2.glb`, `models/nature/path-3.glb`, `models/nature/path-4.glb`, `models/nature/iron-fence.glb`, `models/nature/iron-fence-broken.glb`, `models/nature/pillar.glb`, `models/nature/arch.glb`, `models/nature/lantern-post.glb`, `models/nature/lantern.glb`, `models/nature/pumpkin.glb`, `models/nature/pumpkin-face.glb`. Changed: other sizes and colours, one shared picture
- [KayKit Platformer Pack](https://kaylousberg.itch.io/kaykit-platformer), CC0-1.0, read on 2026-12-24
  - level/platforms: `models/platforms/arrow-sign.glb`, `models/platforms/flag.glb`, `models/platforms/flag-pole.glb`, `models/platforms/goal.glb`, `models/platforms/hoop.glb`, `models/platforms/planks.glb`, `models/platforms/planks-long.glb`, `models/platforms/platform.glb`, `models/platforms/platform-arrow.glb`, `models/platforms/platform-long.glb`, `models/platforms/platform-red.glb`, `models/platforms/platform-small.glb`. Changed: smaller, in the colours of this set, with the top of each platform at its origin. `art/make.py` does it
- [KayKit Platformer Pack 1.0](https://kaylousberg.itch.io/kaykit-platformer), CC0-1.0, read on 2026-12-24
  - prop/treasure: `models/treasure/heart.glb`, `models/treasure/star.glb`. Changed: scaled for the persons, one mesh, a picture of 128 texels; the chest has five movements
- [KayKit RPG Tools Bits 1.0](https://kaylousberg.itch.io/rpg-tools-bits), CC0-1.0, read on 2026-12-24
  - prop/tools: `models/tools/axe.glb`, `models/tools/pickaxe.glb`, `models/tools/shovel.glb`, `models/tools/hammer.glb`, `models/tools/mallet.glb`, `models/tools/saw.glb`, `models/tools/knife.glb`, `models/tools/trowel.glb`, `models/tools/wrench.glb`, `models/tools/torch.glb`, `models/tools/lantern.glb`, `models/tools/bucket.glb`, `models/tools/magnifying-glass.glb`, `models/tools/map.glb`, `models/tools/journal.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
- [KayKit Restaurant Bits 1.0](https://kaylousberg.itch.io/restaurant-bits), CC0-1.0, read on 2026-12-24
  - prop/items: `models/food/carrot.glb`, `models/food/cheese.glb`, `models/food/ham.glb`, `models/food/steak.glb`, `models/food/stew.glb`, `models/food/tomato.glb`. Changed: scaled to 0.4, a picture of 128 texels
- [KayKit Skeletons 1.1](https://kaylousberg.itch.io/kaykit-skeletons), CC0-1.0, read on 2026-12-24
  - character/hands: `models/hands/skeleton-hands.glb`. Changed: the arms alone, turned to -Z, scaled to 0.8, a picture of 128 texels
  - character/skeleton: `models`. Changed: turned to -Z, scaled to 0.8, one mesh, fewer bones, no clips, a picture of 256 texels; hats and eyes are files of their own
  - character/skeleton-mage: `models`. Changed: turned to -Z, scaled to 0.8, one mesh, fewer bones, no clips, a picture of 256 texels; hats and eyes are files of their own
  - character/skeleton-warrior: `models`. Changed: turned to -Z, scaled to 0.8, one mesh, fewer bones, no clips, a picture of 256 texels; hats and eyes are files of their own
  - weapon/blades: `models/blades/bone-sword.glb`, `models/blades/bone-axe.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
  - weapon/bows: `models/bows/bone-crossbow.glb`, `models/bows/bone-quiver.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
  - weapon/shields: `models/shields/skull.glb`, `models/shields/worn.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
  - weapon/staffs: `models/staffs/skull-staff.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels

**Kenney**

- [Blaster Kit 2.1](https://kenney-assets.itch.io/blaster-kit), CC0-1.0, read on 2026-12-24
  - weapon/guns: `models/guns/pistol.glb`, `models/guns/hand-cannon.glb`, `models/guns/smg.glb`, `models/guns/rifle.glb`, `models/guns/shotgun.glb`, `models/guns/sniper.glb`, `models/guns/minigun.glb`, `models/guns/launcher.glb`, `models/guns/grenade.glb`, `models/guns/canister.glb`, `models/guns/magazine.glb`, `models/guns/dart.glb`, `models/guns/target.glb`. Changed: turned, scaled for the persons, one mesh, a picture of 128 texels
- [Board Game Icons](https://kenney-assets.itch.io/board-game-icons), CC0-1.0, read on 2026-12-24
  - flat/board: `sprites/board/pieces.webp`. Changed: the six chess men, with a round body and a light
  - flat/icons: `sprites/icons.webp`. Changed: 80 of them, packed as white pictures
- [Boardgame Pack](https://opengameart.org/content/boardgame-pack), CC0-1.0, read on 2026-12-24
  - flat/board: `sprites/board/pieces.webp`, `sounds/board`. Changed: pieces and chips drawn anew from their outlines with a round body and a light; coins, cubes and gems are our own
  - flat/cards: `sounds/cards`. Changed: 
- [Car Kit](https://kenney-assets.itch.io/car-kit), CC0-1.0, read on 2026-12-24
  - level/track: `models/track/cone.glb`, `models/track/box.glb`. Changed: in metres, in the colours of this set. `art/make.py` does it
- [Car Kit 3.1](https://kenney-assets.itch.io/car-kit), CC0-1.0, read on 2026-12-24
  - vehicle/cars: `models/car`. Changed: one and a half times as large, turned to look to -Z, each wheel its own part, the kart with all five drivers in one file, pictures as WebP: art/make.sh
- [Cursor Pack](https://opengameart.org/content/cursor-pack-1), CC0-1.0, read on 2026-12-24
  - ui/cursors: `sprites/cursors.webp`. Changed: 57 of them with a soft shadow, packed into one picture
- [Cursor Pixel Pack](https://opengameart.org/content/cursor-pixel-pack), CC0-1.0, read on 2026-12-24
  - ui/cursors: `sprites/cursors-pixel.webp`. Changed: the same 57, four times as large and packed into one picture
- [Input Prompts](https://kenney-assets.itch.io/input-prompts), CC0-1.0, read on 2026-12-24
  - ui/prompts: `sprites`. Changed: 163 of them with ink, an edge and a lower side, packed into one picture
- [Modular Space Kit 1.0](https://opengameart.org/content/modular-space-kit), CC0-1.0, read on 2026-12-24
  - level/base: `models/base/wall.glb`, `models/base/wall-detail.glb`, `models/base/corner.glb`, `models/base/outer.glb`, `models/base/column.glb`, `models/base/floor.glb`, `models/base/floor-panel.glb`, `models/base/floor-vent.glb`, `models/base/cables.glb`, `models/base/gate.glb`, `models/base/door-left.glb`, `models/base/door-right.glb`, `models/base/heavy-left.glb`, `models/base/heavy-right.glb`, `textures/base.webp`. Changed: 0.75 of its size and walls a little lower for storeys of 3 m, doors cut in two leaves, corners without their floor, one shared picture
- [New Platformer Pack 1.0](https://opengameart.org/content/new-platformer-pack), CC0-1.0, read on 2026-12-24
  - flat/hero: `sprites/hero`. Changed: clips made from the shapes of the drawings, packed into one picture for each colour
  - flat/platformer: `sprites/platformer`. Changed: corners added to the ground, mirrored slopes, frames drawn between the poses, all packed into few pictures
- [Racing Kit](https://opengameart.org/content/racing-kit), CC0-1.0, read on 2026-12-24
  - level/track: `models/track/arch.glb`, `models/track/barrier.glb`, `models/track/fence.glb`, `models/track/flag.glb`, `models/track/flag-green.glb`, `models/track/flag-red.glb`, `models/track/gate.glb`, `models/track/lights.glb`, `models/track/pits.glb`, `models/track/stand.glb`, `models/track/stand-covered.glb`, `models/track/tent.glb`, `models/track/tent-closed.glb`. Changed: each at its own origin, in metres, in the colours of this set. `art/make.py` does it
- [Space Station Kit 1.0](https://kenney-assets.itch.io/space-station-kit), CC0-1.0, read on 2026-12-24
  - level/base: `models/base/bed.glb`, `models/base/blanket.glb`, `models/base/chair.glb`, `models/base/stool.glb`, `models/base/computer.glb`, `models/base/console.glb`, `models/base/server.glb`, `models/base/desk.glb`, `models/base/barrel.glb`, `models/base/tank.glb`, `models/base/barrel-wide.glb`, `models/base/capsule.glb`, `models/base/capsule-open.glb`, `models/base/display.glb`, `models/base/display-wide.glb`, `models/base/table.glb`, `models/base/table-large.glb`, `models/base/table-map.glb`, `models/base/table-planet.glb`, `models/base/pipe.glb`, `models/base/pipe-bend.glb`, `models/base/pipe-ring.glb`, `models/base/frame.glb`, `models/base/switch.glb`, `models/base/skip.glb`, `models/base/skip-full.glb`, `models/base/bed-double.glb`, `models/base/blanket-double.glb`, `models/base/counter.glb`, `textures/base-things.webp`. Changed: 2 m for one of its units, turned to look to -Z, one shared picture
- [Starter Kit Racing](https://github.com/KenneyNL/Starter-Kit-Racing), CC0-1.0, read on 2026-12-24
  - move/car: `sounds/car`. Changed: nothing: engine, skid (by Landeplage) and impact
  - sound/engines: `sounds/engines`. Changed: the takes of an engine and of wheels that slide (by Landeplage), cut to loops without a seam, other turns made from them
- [Toy Car Kit](https://opengameart.org/content/toy-car-kit), CC0-1.0, read on 2026-12-24
  - level/track: `models/track/item-box.glb`. Changed: in metres, in the colours of this set. `art/make.py` does it
- [UI Pack Adventure](https://opengameart.org/content/ui-pack-adventure), CC0-1.0, read on 2026-12-24
  - ui/adventure: `sprites/ui`. Changed: only its corners and its ribbon, in other colours and with another curve

**lentikula**

- [Sci-Fi Weapon Shots](https://lentikula.itch.io/sci-fi-weapon-shots-sfx-freecc0), CC0-1.0, read on 2026-12-24
  - sound/shots: `sounds/shots`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file

**Nicholas A. Judy**

- [The Complete Designer's Choice SFX Collection](https://archive.org/details/designers-choice-complete), CC0-1.0, read on 2026-12-24
  - sound/ambience: `sounds/ambience`. Changed: cut to loops without a seam or to single sounds, cleaned, brought to one loudness. `art/make.py` names the take behind each file
  - sound/combat: `sounds/combat`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file
  - sound/shots: `sounds/shots`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file
  - sound/steps: `sounds/steps`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file
  - sound/world: `sounds/world`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file

**Not Jam**

- [Not Jam Music Pack 2](https://not-jam.itch.io/not-jam-music-pack-2), CC0-1.0, read on 2026-12-24
  - music/victory: `music/victory.ogg`. Changed: cut to the sample of its bars, brought to one loudness, smaller

**Nox_Sound_Design**

- [Essentials Series](https://nox-sound-design.itch.io/essentials-series-sfx-nox-sound), CC0-1.0, read on 2026-12-24
  - sound/ambience: `sounds/ambience`. Changed: cut to loops without a seam or to single sounds, cleaned, brought to one loudness. `art/make.py` names the take behind each file
  - sound/combat: `sounds/combat`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file
  - sound/engines: `sounds/engines`. Changed: cut to loops without a seam, higher and lower turns made from them, brought to one loudness. `art/make.py` names the take behind each file
  - sound/shots: `sounds/shots`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file
  - sound/steps: `sounds/steps`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file
  - sound/world: `sounds/world`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file

**Pixel-Boy and AAA**

- [Ninja Adventure Asset Pack](https://pixel-boy.itch.io/ninja-adventure-asset-pack), CC0-1.0, read on 2026-12-24
  - flat/town: `sprites/town`. Changed: a chosen part, tiles sorted for the engine, packed without empty cells, sword drawn into the blows, clips made
  - start/adventure: `game/assets/sprites`. Changed: a chosen part, packed into a few sheets with clips, some pictures drawn over or added

**pixel-boy and AAA**

- [Ninja Adventure Asset Pack](https://pixel-boy.itch.io/ninja-adventure-asset-pack), CC0-1.0, read on 2026-12-24
  - sound/ambience: `sounds/ambience`. Changed: cut to loops without a seam or to single sounds, cleaned, brought to one loudness. `art/make.py` names the take behind each file

**Pixel-boy, Sparklin Labs**

- [Superpowers asset packs](https://github.com/sparklinlabs/superpowers-asset-packs), CC0-1.0, read on 2026-12-24
  - sound/engines: `sounds/engines`. Changed: cut to loops without a seam, higher and lower turns made from them, brought to one loudness. `art/make.py` names the take behind each file
  - sound/shots: `sounds/shots`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file
  - sound/world: `sounds/world`. Changed: cut, cleaned, brought to one loudness, and some layered with others. `art/make.py` names the take behind each file

**Quaternius**

- [Cyberpunk Game Kit](https://quaternius.com/packs/cyberpunkgamekit.html), CC0-1.0, read on 2026-12-24
  - character/drone: `models/drone.glb`. Changed: a second arm, a smaller gun, an eye that shines and moves, a jet, new colors, and all clips but the one with the claw
- [Platformer Game Kit](https://quaternius.com/packs/ultimateplatformer.html), CC0-1.0, read on 2026-12-24
  - character/bee: `models/bee.glb`. Changed: a sting, larger wings on the back, light in the eyes, a mouth that shuts, new colors, a skeleton of its own, and new clips
  - character/crab: `models/crab.glb`. Changed: claws that open, legs that walk, light in the eyes, a mouth that shuts, new colors, a skeleton of its own, and new clips
- [Ultimate Animated Animals](https://quaternius.com/packs/ultimateanimatedanimals.html), CC0-1.0, read on 2026-12-24
  - character/cow: `models/cow.glb`. Changed: rounder shapes, other proportions and colors, shining eyes, paws that do not slide, and new clips: trot, turns, a curve, backwards, call
  - character/deer: `models/deer.glb`. Changed: rounder shapes, other proportions and colors, shining eyes, paws that do not slide, and new clips: trot, turns, a curve, backwards, call
  - character/fox: `models/fox.glb`. Changed: rounder shapes, other proportions and colors, shining eyes, paws that do not slide, and new clips: trot, turns, a curve, backwards, call, sit
  - character/horse: `models/horse.glb`. Changed: rounder shapes, other proportions and colors, shining eyes, paws that do not slide, and new clips: trot, turns, a curve, backwards, call
  - character/husky: `models/husky.glb`. Changed: rounder shapes, other proportions and colors, shining eyes, paws that do not slide, and new clips: trot, turns, a curve, backwards, call, sit
  - character/stag: `models/stag.glb`. Changed: rounder shapes, other proportions and colors, shining eyes, paws that do not slide, and new clips: trot, turns, a curve, backwards, call
  - character/wolf: `models/wolf.glb`. Changed: rounder shapes, other proportions and colors, shining eyes, paws that do not slide, and new clips: trot, turns, a curve, backwards, howl, sit
- [Ultimate Platformer Pack](https://quaternius.com/packs/ultimateplatformer.html), CC0-1.0, read on 2026-12-24
  - level/platforms: `models/platforms/ball.glb`, `models/platforms/block.glb`, `models/platforms/bricks.glb`, `models/platforms/cloud.glb`, `models/platforms/cloud-small.glb`, `models/platforms/coin.glb`, `models/platforms/crate.glb`, `models/platforms/gem-blue.glb`, `models/platforms/gem-green.glb`, `models/platforms/gem-pink.glb`, `models/platforms/heart.glb`, `models/platforms/key.glb`, `models/platforms/pipe.glb`, `models/platforms/saw.glb`, `models/platforms/star.glb`, `models/platforms/tower.glb`. Changed: other sizes and the colours of this set, lighter at the top. `art/make.py` does it
- [Ultimate Space Kit](https://quaternius.com/packs/ultimatespacekit.html), CC0-1.0, read on 2026-12-24
  - level/space: `models/space`. Changed: in metres, one mesh each: art/make.sh. An asteroid is two of the rocks in each other.
  - vehicle/ships: `models/ship`. Changed: smaller, turned to look to -Z, one mesh each: art/make.sh. The paints are brighter, with `look.colors` in the prefabs. The drone is made of simple shapes.
- [Universal Animation Library](https://quaternius.com/packs/universalanimationlibrary.html), CC0-1.0, read on 2026-12-24
  - animation/person: `animations/person.glb`. Changed: crouching, swimming, rolling, pushing, talking and dancing, brought onto these bones
- [Universal Animation Library 2](https://quaternius.com/packs/universalanimationlibrary2.html), CC0-1.0, read on 2026-12-24
  - animation/person: `animations/person.glb`. Changed: strikes, a parry, slides, falls, carrying and work on a field, brought onto these bones

**Rico Cilliers, Charlotte Baglioni, Dario Barresi**

- [Japanese Stone Wall](https://polyhaven.com/a/japanese_stone_wall), CC0-1.0, read on 2026-12-24
  - material/stone: `textures/stone-wall/`. Changed: evened, painted, 512 texels

**Rob Tuytel**

- [Brown Mud 03](https://polyhaven.com/a/brown_mud_03), CC0-1.0, read on 2026-12-24
  - material/ground: `textures/mud/`. Changed: evened, painted, 512 texels
- [Brown Mud Dry](https://polyhaven.com/a/brown_mud_dry), CC0-1.0, read on 2026-12-24
  - material/ground: `textures/dirt/`. Changed: evened, painted, 512 texels
- [Brown Planks 03](https://polyhaven.com/a/brown_planks_03), CC0-1.0, read on 2026-12-24
  - material/building: `textures/planks/`. Changed: evened, painted, 512 texels
- [Cobblestone Floor 08](https://polyhaven.com/a/cobblestone_floor_08), CC0-1.0, read on 2026-12-24
  - material/stone: `textures/cobblestone/`. Changed: evened, painted, 512 texels
- [Concrete Layers 02](https://polyhaven.com/a/concrete_layers_02), CC0-1.0, read on 2026-12-24
  - material/building: `textures/concrete/`. Changed: evened, painted, 512 texels
- [Floor Tiles 06](https://polyhaven.com/a/floor_tiles_06), CC0-1.0, read on 2026-12-24
  - material/floor: `textures/marble/`. Changed: evened, painted, 512 texels
- [Medieval Blocks 03](https://polyhaven.com/a/medieval_blocks_03), CC0-1.0, read on 2026-12-24
  - material/stone: `textures/castle/`. Changed: evened, painted, 512 texels
- [Red Brick 03](https://polyhaven.com/a/red_brick_03), CC0-1.0, read on 2026-12-24
  - material/building: `textures/brick/`. Changed: evened, painted, 512 texels

**Rob Tuytel, Dimitrios Savva**

- [Forest Leaves 03](https://polyhaven.com/a/forest_leaves_03), CC0-1.0, read on 2026-12-24
  - material/ground: `textures/forest-floor/`. Changed: evened, painted, 512 texels

**Tallbeard Studios, Abstraction (Ben Burnes)**

- [Music Loop Bundle](https://tallbeard.itch.io/music-loop-bundle), CC0-1.0, read on 2026-12-24
  - music/explore: `music/explore-calm.ogg`, `music/explore-more.ogg`, `music/explore-full.ogg`. Changed: cut to the sample of its bars, brought to one loudness, smaller
  - music/fight: `music/fight-steady.ogg`, `music/fight-aim.ogg`, `music/fight-fire.ogg`, `music/fight-dark-a.ogg`, `music/fight-dark-b.ogg`, `music/fight-dark-c.ogg`. Changed: cut to the sample of its bars, brought to one loudness, smaller
  - music/horror: `music/horror.ogg`, `music/horror-hunt.ogg`. Changed: cut to the sample of its bars, brought to one loudness, smaller
  - music/menu: `music/menu.ogg`. Changed: cut to the sample of its bars, brought to one loudness, smaller
  - music/platformer: `music/platformer.ogg`, `music/cheeky-groove.ogg`, `music/cheeky-melody.ogg`, `music/cheeky-second.ogg`, `music/cheeky-fast.ogg`. Changed: cut to the sample of its bars, brought to one loudness, smaller
  - music/puzzle: `music/puzzle-pause.ogg`, `music/puzzle-chords.ogg`, `music/puzzle-tones.ogg`. Changed: cut to the sample of its bars, brought to one loudness, smaller
  - music/race: `music/race-low.ogg`, `music/race-middle.ogg`, `music/race-high.ogg`. Changed: cut to the sample of its bars, brought to one loudness, smaller

**Tomás Laulhé (Quaternius), with changes by Don McCurdy**

- [Animated Robot (RobotExpressive)](https://quaternius.com/packs/animatedrobot.html), CC0-1.0, read on 2026-12-24
  - character/robot: `models/robot.glb`. Changed: smooth edges, eyes with light, an antenna, a lamp, new colors, faces, feet that do not slide, and new clips: turns, backwards, more blows, hurt, sit, sleep, talk, look, interact

<!-- </kits> -->

## FreeType

Portions of this software are copyright © 2026 The FreeType Project (https://freetype.org). All rights reserved.
