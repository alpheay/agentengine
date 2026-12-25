#!/bin/sh
# Makes the models of this piece from what its author has published, see `source` in kit.toml. `RAW` is the folder with
# the unpacked archives. At the top of the engine: RAW=.. sh kits/character/astronaut/art/make.sh
set -e
tidy="cargo run --release -q -p agentengine-animation --example tidy --"

out=kits/character/astronaut/assets/models
from="$RAW/KayKit_Adventurers_2.0_FREE/Characters/gltf"
# The knight without helmet and cloak. The scale is that of all figures with these bones, so that they can share their
# clips. The heads are files of their own: under the glass there can be anybody.
$tidy "$from/Knight.glb" --out $out/astronaut.glb \
    --scale 0.8 --motion false --texture 128 --picture webp --one_side true \
    --drop '["Knight_Cape", "Knight_Helmet", "Knight_HelmetVisor"]' --parts.astronaut-head-1 Knight_Head
head() {
    $tidy "$from/$1.glb" --out "$out/$2-rest.glb" \
        --scale 0.8 --motion false --texture 128 --picture webp --one_side true "--parts.$2" "$1_Head"
    rm "$out/$2-rest.glb"
}
head Mage astronaut-head-2
head Rogue astronaut-head-3
head Ranger astronaut-head-4
