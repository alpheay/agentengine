# tidy: small, clean models

An example of `agentengine-animation` that turns `.glb` and `.gltf` files, as artists and their tools leave them,
into one that a game should ship. It runs on the computer of the developer, and the game reads what it wrote.
`agentengine check --model FILE` says before whether a file needs it, and for what.

```sh
cargo run --release -p agentengine-animation --example tidy -- hero.glb --out assets/hero.glb --height 1.8
cargo run --release -p agentengine-animation --example tidy              # All options with their comments.
```

It always does this:

- Turns a body so that it looks to -Z, by its left and right bones, and puts the lowest point at y = 0. The bones,
  the clips and the mesh are turned and scaled themselves, so no node has a scale that a game must know about.
- Leaves out nodes that bend nothing: helpers of the animator (`IK-foot.l`, `control-..`), empty ones, cameras.
- Joins everything that has the same material and moves together. The helmet, the cape and the arms of a character
  become one mesh with one skin, which is one draw instead of fifteen.
- Welds equal vertices, stores normals, weights and texture coordinates in 8 or 16 bits, and drops the rest.
- Keeps as few keys as an error of `error` millimetres allows. It is measured at every bone and at points 10 cm
  beside hands, feet and head, in the whole body and not bone by bone, and once more in the file that was written.
  What never moves has one key or none.
- Scales pictures down to `texture` and stores them as WebP, or as JPEG where that is much smaller.

## A library of characters

One file for the clips and one for each body. All of them get the same `scale`, which keeps the proportions between
them: take the number that is printed for the first one with `height`.

```toml
# person.toml: `tidy person.toml`
files = ["raw/Knight.glb", "raw/more_clips.glb"]   # The first one gives the bones, the others only clips.
out = "assets/animations/person.glb"
shapes = false
scale = 0.73
error = 1.0
footsteps = true                              # An event `footstep` where a foot comes down.
backwards = "run_back"                        # From the end to the start, for a pack that cannot run backwards.
[clips]                                       # Only these, by their new names.
idle = "Idle"
walk = "Walking_A"
strike = "1H_Melee_Attack_Chop"
run_back = "Running_A"
[cut]
strike = [0.1, 0.9]                           # Seconds of the old clip.
[events]
strike = { hit = 0.4 }                        # Seconds of the new one.
```

```toml
# knight.toml
files = ["raw/Knight.glb"]
out = "assets/people/knight.glb"
motion = false                                # No clips: `clips_from = "animations/person.glb"` in the graph.
scale = 0.73
texture = 512
drop = ["Round_Shield"]                       # Nodes with all below them.
parts = { sword = "1H_Sword" }                # A file of its own: assets/people/sword.glb
colors = { skin = "#eabc92", cloth = "#da4045", metal = "#778185" }
```

- `parts`: the origin of such a file is the bone that held it, or for a helmet with weights the bone that moves most of
  it. The tool prints the line that puts it back, `attached = { bone = "handslot.r" }`.
- `colors` gives each face the material whose colour is nearest to that of its place in the picture. Many characters
  have one small picture with all colours in it, and this makes regions of it that a scene can paint. The tool prints
  the colours that it finds, with their share and the bones they are on. Each material is one more draw. It is not
  needed for the `look` of `agentengine-game`, which also finds colours in the picture itself.
- `apart = { gem = "#2f7fe0" }` writes the faces of that colour of a thing without bones as a file of its own. A scene
  puts it at the same place with a `material` that shines, which `look` cannot do.
- `one_side = true` draws faces from their front alone. Many files say otherwise without a need. It is less work, and
  only then the flash of `look` covers a thing without bones. Look at capes and leaves afterwards.
- Every option is also an argument, `--texture 512`, `--clips.walk Walking_A`. What stands later wins.
- `share = "assets/textures/castle.webp"` writes the picture beside the models and not into them. For the parts of a level,
  which have one picture together.
- For a thing without bones: `--center true`, and `--turn 90` if it looks the wrong way.

It prints what became of nodes, vertices, pictures and each clip, with the largest error, the speed over the ground
that suits it, and what is wrong with a clip, for example that it does not loop.

Characters of a CC0 pack (KayKit Adventurers), each a file of 3.6 MB with a picture of 1024 texels and 76 clips:

| | before | after |
|---|---|---|
| one character with a picture of 512 texels, without weapons | 3,660 KB, 15 surfaces | 160 to 182 KB, 1 surface |
| all 76 clips, no bone more than 1 mm away | 3,660 KB, 84,661 keys | 674 KB, 38,867 keys |
| 25 clips for a game | | 215 KB |

Not carried over: morph targets, lights, a second pair of texture coordinates and levels of detail. The report says so
if the file had some.
