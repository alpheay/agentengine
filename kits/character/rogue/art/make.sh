#!/bin/sh
# Makes the models of this piece from what its author has published, see `source` in kit.toml. `RAW` is the folder with
# the unpacked archives. At the top of the engine: RAW=.. sh kits/character/rogue/art/make.sh
set -e
tidy="cargo run --release -q -p agentengine-animation --example tidy --"

out=kits/character/rogue/assets/models
# The scale is that of all figures with these bones, so that they can share their clips. What sits on the head is a file
# of its own: a scene can take it off, or put it on somebody else.
$tidy "$RAW/KayKit_Adventurers_2.0_FREE/Characters/gltf/Rogue.glb" --out $out/rogue.glb \
    --scale 0.8 --motion false --texture 256 --picture webp --one_side true \
    
$tidy "$RAW/KayKit_Adventurers_2.0_FREE/Characters/gltf/Rogue_Hooded.glb" --out $out/rogue-hooded.glb \
    --scale 0.8 --motion false --texture 256 --picture webp --one_side true
