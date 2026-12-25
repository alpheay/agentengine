# Valley

A walk through four lands that are nothing but text: a valley with woods, a meadow and a lake, an autumn of folded
paper, a red desert in the evening, and mountains in the snow. There is no picture and no model in this folder. Begin
with [`assets/scenes/main.toml`](assets/scenes/main.toml).

```sh
cargo run --release                                 # play: WASD, mouse, Space, 1 to 4 travel, the left button paints
agentengine run "send walk x=0 y=1 --for 90; shot"  # look, in this folder
agentengine run "scene snow; step 5; sheet game,iso,top"
agentengine test                                    # tests/walk.play
```

What to look up here:

- Land from a few numbers with a lake and a path, and what grows where ([`main.toml`](assets/scenes/main.toml)).
- The look of large triangles ([`autumn.toml`](assets/scenes/autumn.toml)), of rock and sand
  ([`desert.toml`](assets/scenes/desert.toml)) and of snow that lies on trees ([`snow.toml`](assets/scenes/snow.toml)).
- Somebody who stands on whatever is below ([`hiker.toml`](assets/prefabs/hiker.toml)).
- Footprints and marks with `step.decal`, and a camera that stays out of the hills ([`src/main.rs`](src/main.rs)).

Change a number while the game runs, and the land is another one a moment later.
