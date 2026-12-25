#!/bin/sh
# Makes the models of this piece: some by make.py, the others from what their authors have published, see `source` in
# kit.toml. `RAW` is the folder with the unpacked archives. At the top of the engine:
# RAW=.. sh kits/prop/treasure/art/make.sh
set -e
art=kits/prop/treasure/art
out=kits/prop/treasure/assets/models/treasure
raw=target/treasure
mkdir -p "$raw"
from="$RAW/KayKit_Dungeon_Pack_1.1_FREE/Assets/gltf"
python3 "$art/make.py" "$raw" "$from/chest.gltf"

cp "$raw/pickup.glb" "$out/pickup.glb"

model() {
    name=$1 file=$2
    shift 2
    cargo run --release -q -p agentengine-animation --example tidy -- "$file" --out "$out/$name.glb" --ground false \
        --texture 128 --picture webp --one_side true "$@"
}

for name in crown bag goblet ring coin coins many-coins chest-coins potion potion-tall potion-small; do
    model $name "$raw/$name.glb"
done
for name in gem emerald crystal ring-gem potion-glass potion-tall-glass potion-small-glass potion-drink \
    potion-tall-drink potion-small-drink; do
    model $name "$raw/$name.glb"
done
# The lid is a bone, and the front looks to -Z.
model chest "$raw/chest.gltf" --scale 0.8 --turn 180
model key "$from/key.gltf" --scale 0.6
model keyring "$from/keyring.gltf" --scale 0.5
from="$RAW/KayKit_Platformer_Pack_1.0_FREE/Assets/gltf"
model heart "$from/red/heart_red.gltf" --scale 0.4
model star "$from/yellow/star_yellow.gltf" --scale 0.4
