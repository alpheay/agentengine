#!/bin/sh
# Makes the models of this piece from what their authors have published, see `source` in kit.toml. `RAW` is the folder
# with the unpacked archives. At the top of the engine: RAW=.. sh kits/weapon/bows/art/make.sh
set -e
out=kits/weapon/bows/assets/models/bows
# A new name, the file, and more options. 0.8 is the scale of the persons, and the origin stays where the hand is.
model() {
    name=$1 file=$2
    shift 2
    cargo run --release -q -p agentengine-animation --example tidy -- "$file" --out "$out/$name.glb" --scale 0.8 \
        --ground false --texture 128 --picture webp --one_side true "$@"
}

from="$RAW/KayKit_Adventurers_2.0_FREE/Assets/gltf"
model bow "$from/bow.gltf"
model crossbow "$from/crossbow_1handed.gltf" --turn 180
model heavy-crossbow "$from/crossbow_2handed.gltf" --turn 180
model arrow "$from/arrow_bow.gltf" --turn 180
model bolt "$from/arrow_crossbow.gltf" --turn 180
model arrows "$from/arrow_bow_bundle.gltf"
model quiver "$from/quiver.gltf"

from="$RAW/KayKit_FantasyWeaponsBits_1.0_FREE/Assets/gltf"
model longbow "$from/bow_A.gltf"
model horn-bow "$from/bow_B.gltf"

from="$RAW/KayKit_Skeletons_1.1_FREE/assets/gltf"
model bone-crossbow "$from/Skeleton_Crossbow.gltf" --turn 180
model bone-quiver "$from/Skeleton_Quiver.gltf"

# The strings of the bows are half ones that follow the hand.
python3 kits/weapon/bows/art/string.py "$out/string.glb"
