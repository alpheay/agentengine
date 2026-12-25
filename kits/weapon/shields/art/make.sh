#!/bin/sh
# Makes the models of this piece from what their authors have published, see `source` in kit.toml. `RAW` is the folder
# with the unpacked archives. At the top of the engine: RAW=.. sh kits/weapon/shields/art/make.sh
set -e
out=kits/weapon/shields/assets/models/shields
# A new name, the file, and more options. 0.8 is the scale of the persons, and the origin stays where the hand is.
model() {
    name=$1 file=$2
    shift 2
    cargo run --release -q -p agentengine-animation --example tidy -- "$file" --out "$out/$name.glb" --scale 0.8 \
        --ground false --texture 128 --picture webp --one_side true "$@"
}

from="$RAW/KayKit_Adventurers_2.0_FREE/Assets/gltf"
model round "$from/shield_round_color.gltf"
model wooden "$from/shield_round.gltf"
model heater "$from/shield_badge_color.gltf"
model spikes "$from/shield_spikes_color.gltf"
model tower "$from/shield_square_color.gltf"

from="$RAW/KayKit_FantasyWeaponsBits_1.0_FREE/Assets/gltf"
model buckler "$from/shield_A.gltf"
model kite "$from/shield_B.gltf"
model wall "$from/shield_C.gltf"

from="$RAW/KayKit_Skeletons_1.1_FREE/assets/gltf"
model skull "$from/Skeleton_Shield_Large_A.gltf"
model worn "$from/Skeleton_Shield_Small_A.gltf"
