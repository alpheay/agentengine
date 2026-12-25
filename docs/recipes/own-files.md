# How do I use my own pictures, models and sounds?

<!-- words: import, import settings, asset, assets, own model, 3d model, my own picture, own image, texture, png, webp, jpg, svg, glb, gltf, fbx, obj, Blender, ogg, wav, mp3, font, ttf, load, Resources.Load, preload, res://, Addressables, Asset Store, download, scale, too big, too small, material -->

Put the file into `assets` and write its name. There is no import: the engine reads it as it is, and again when it
changes while the game runs. The names of what comes with the engine work the same way, and a file of the same name
takes their place.

```text
assets/sprites/hero.png       sprite = { image = "sprites/hero.png", size = [0, 1.4] }    # 0: as wide as it is in the picture.
assets/models/tree.glb        mesh.model.file = "models/tree.glb"                         # A thing. `solid = {}` beside it.
assets/models/hero.glb        animator = { model = "models/hero.glb" }                    # A figure: every clip is a state.
assets/textures/bark.webp     material = { texture = "textures/bark.webp", tile = 2 }
assets/sounds/bark.ogg        sound = { file = "bark" }, and step.sound("bark", at)
assets/music/theme.ogg        music = { name = "theme" }
assets/fonts/title.ttf        text2 = { text = "Hello", font = "fonts/title.ttf" }
```

- **Pictures**: png, webp, jpg, svg. A sheet with several pictures has a file beside it: `agentengine describe sheets`.
- **Models**: glb and gltf, a unit is a metre, up is Y, and whoever walks looks to -Z. From an fbx or a blend make a glb
  with Blender: `blender hero.blend -b --python-expr "import bpy; bpy.ops.export_scene.gltf(filepath='hero.glb')"`.
- **Sounds**: ogg and wav. An mp3 becomes an ogg with `ffmpeg -i bark.mp3 bark.ogg`.
- **Fonts**: ttf and otf, for a `text2` in the world. The interface has its own two.
- Whoever has made a file says what others may do with it. Write that down in `CREDITS.md` beside `Cargo.toml`.

```sh
agentengine check
agentengine describe assets
agentengine run "shot --view hero"             # `hero` is the name of an entity. It fills the picture.
agentengine kits
```

`check` names files that are missing or wrong, with the closest name. A model that is too large, lies on its side or
looks backwards gets a `scale` and a `rotation` in the `transform` of its entity. Before you search for files look at
`kits`: most of what a game needs is there, in one style and free for every use.
