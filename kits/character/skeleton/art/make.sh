#!/bin/sh
# Makes the models of this piece from what its author has published, see `source` in kit.toml. `RAW` is the folder with
# the unpacked archives. At the top of the engine: RAW=.. sh kits/character/skeleton/art/make.sh
set -e
tidy="cargo run --release -q -p agentengine-animation --example tidy --"

out=kits/character/skeleton/assets/models
# The scale is that of all figures with these bones, so that they can share their clips. What sits on the head is a file
# of its own: a scene can take it off, or put it on somebody else.
$tidy "$RAW/KayKit_Skeletons_1.1_FREE/characters/gltf/Skeleton_Minion.glb" --out $out/skeleton.glb \
    --scale 0.8 --motion false --texture 256 --picture webp --one_side true \
    --parts.skeleton-eyes Skeleton_Minion_Eyes
$tidy "$RAW/KayKit_Skeletons_1.1_FREE/characters/gltf/Skeleton_Rogue.glb" --out $out/skeleton-rogue.glb \
    --scale 0.8 --motion false --texture 256 --picture webp --one_side true \
    --parts.skeleton-hood Skeleton_Rogue_Hood --parts.skeleton-rogue-eyes Skeleton_Rogue_Eyes
