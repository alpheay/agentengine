#!/bin/sh
# Makes the models of this piece from what their authors have published, see `source` in kit.toml. `RAW` is the folder
# with the unpacked archives. At the top of the engine: RAW=.. sh kits/weapon/blades/art/make.sh
set -e
out=kits/weapon/blades/assets/models/blades
# A new name, the file, and more options. 0.8 is the scale of the persons, and the origin stays where the hand is.
model() {
    name=$1 file=$2
    shift 2
    cargo run --release -q -p agentengine-animation --example tidy -- "$file" --out "$out/$name.glb" --scale 0.8 \
        --ground false --texture 128 --picture webp --one_side true "$@"
}

from="$RAW/KayKit_Adventurers_2.0_FREE/Assets/gltf"
model sword "$from/sword_1handed.gltf"
model greatsword "$from/sword_2handed_color.gltf"
model dagger "$from/dagger.gltf"
model axe "$from/axe_1handed.gltf"
model battle-axe "$from/axe_2handed.gltf"

from="$RAW/KayKit_FantasyWeaponsBits_1.0_FREE/Assets/gltf"
model wooden-sword "$from/sword_A.gltf"
model longsword "$from/sword_B.gltf"
model katana "$from/sword_C.gltf"
model rapier "$from/sword_D.gltf"
model giant-sword "$from/sword_E.gltf"
model stiletto "$from/dagger_B.gltf"
model war-hammer "$from/hammer_A.gltf"
model mace "$from/hammer_B.gltf"
model club "$from/hammer_C.gltf"
model spear "$from/spear_A.gltf"
model halberd "$from/halberd.gltf"

from="$RAW/KayKit_Skeletons_1.1_FREE/assets/gltf"
model bone-sword "$from/Skeleton_Blade.gltf"
model bone-axe "$from/Skeleton_Axe.gltf"
