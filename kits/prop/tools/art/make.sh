#!/bin/sh
# Makes the models of this piece from what their authors have published, see `source` in kit.toml. `RAW` is the folder
# with the unpacked archives. At the top of the engine: RAW=.. sh kits/prop/tools/art/make.sh
set -e
out=kits/prop/tools/assets/models/tools
# A new name, the file, and more options. 0.8 is the scale of the persons, and the origin stays where the
# hand is. Some things are smaller, because their pack has made them for larger hands.
model() {
    name=$1 file=$2
    shift 2
    cargo run --release -q -p agentengine-animation --example tidy -- "$file" --out "$out/$name.glb" --scale 0.8 \
        --ground false --texture 128 --picture webp --one_side true "$@"
}

from="$RAW/KayKit_RPGToolsBits_1.0_FREE/Assets/gltf"
model axe "$from/axe.gltf"
model pickaxe "$from/pickaxe.gltf"
model shovel "$from/shovel.gltf"
model hammer "$from/hammer.gltf"
model mallet "$from/mallet.gltf"
model saw "$from/saw.gltf" --scale 0.45
model knife "$from/knife.gltf" --scale 0.45
model trowel "$from/trowel.gltf" --scale 0.45
model wrench "$from/wrench_A.gltf"
model torch "$from/torch.gltf"
model lantern "$from/lantern.gltf" --scale 0.34
model bucket "$from/bucket_metal.gltf" --scale 0.4
model magnifying-glass "$from/magnifying_glass.gltf" --scale 0.65
model map "$from/map.gltf" --scale 0.45
model journal "$from/journal_open.gltf" --scale 0.6

from="$RAW/KayKit_Adventurers_2.0_FREE/Assets/gltf"
model mug "$from/mug_full.gltf" --scale 0.6

# These two are from here. The shapes come from the piece next door.
raw=target/tools
mkdir -p "$raw"
PYTHONPATH=kits/prop/treasure/art python3 kits/prop/tools/art/make.py "$raw"
model fishing-rod "$raw/fishing-rod.glb" --scale 1
model float "$raw/float.glb" --scale 1
