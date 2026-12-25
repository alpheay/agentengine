#!/bin/sh
# Makes the models of this piece from what their authors have published, see `source` in kit.toml. `RAW` is the folder
# with the unpacked archives. At the top of the engine: RAW=.. sh kits/weapon/staffs/art/make.sh
set -e
out=kits/weapon/staffs/assets/models/staffs
# A new name, the file, and more options. 0.8 is the scale of the persons, and the origin stays where the hand is.
model() {
    name=$1 file=$2
    shift 2
    cargo run --release -q -p agentengine-animation --example tidy -- "$file" --out "$out/$name.glb" --scale 0.8 \
        --ground false --texture 128 --picture webp --one_side true "$@"
}

from="$RAW/KayKit_Adventurers_2.0_FREE/Assets/gltf"
model staff "$from/staff.gltf" --apart.staff-gem '["#5bb56c", "#b0d257", "#339885"]'
model wand "$from/wand.gltf"
model book "$from/spellbook_closed.gltf"
model open-book "$from/spellbook_open.gltf"

from="$RAW/KayKit_FantasyWeaponsBits_1.0_FREE/Assets/gltf"
model crystal-staff "$from/staff_B.gltf" --apart.crystal-staff-gem '["#268fca", "#21569b"]'
model quarterstaff "$from/staff_A.gltf"
model crystal-wand "$from/wand_A.gltf" --apart.crystal-wand-gem '["#2686c3", "#204d93"]'

from="$RAW/KayKit_Skeletons_1.1_FREE/assets/gltf"
model skull-staff "$from/Skeleton_Staff.gltf"
