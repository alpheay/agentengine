#!/bin/sh
# Makes the models of this piece from what their author has published, see `source` in kit.toml. `RAW` is the folder with
# the unpacked archives. At the top of the engine: RAW=.. sh kits/character/hands/art/make.sh
set -e
out=kits/character/hands/assets/models/hands
bones='["root","hips","spine","chest","head","upperarm.l","upperarm.r","lowerarm.l","lowerarm.r","wrist.l","wrist.r","hand.l","hand.r","handslot.l","handslot.r"]'

# hands FILE NAME START PARTS: leaves out these parts of the model, whose names begin with START. The scale is that of
# all figures with these bones, so that they can share their clips.
hands() {
    drop=""
    for part in $4; do drop="$drop,\"$3_$part\""; done
    cargo run --release -q -p agentengine-animation --example tidy -- "$RAW/$1" --out "$out/$2-hands.glb" \
        --scale 0.8 --motion false --texture 128 --picture webp --one_side true --ground false \
        --keep "$bones" --drop "[${drop#,}]"
}
from=KayKit_Adventurers_2.0_FREE/Characters/gltf
hands $from/Knight.glb knight Knight "Body Head Cape Helmet HelmetVisor LegLeft LegRight"
hands $from/Ranger.glb ranger Ranger "Body Head Cape Quiver LegLeft LegRight"
hands $from/Mage.glb mage Mage "Body Head Cape Hat LegLeft LegRight"
hands $from/Rogue.glb rogue Rogue "Body Head Cape LegLeft LegRight"
hands $from/Barbarian.glb barbarian Barbarian "Body Head BearHat LegLeft LegRight"
hands KayKit_Skeletons_1.1_FREE/characters/gltf/Skeleton_Warrior.glb skeleton Skeleton_Warrior \
    "Helmet Body Cloak Eyes Head Jaw LegLeft LegRight"
