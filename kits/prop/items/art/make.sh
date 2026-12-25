#!/bin/sh
# Makes the models of this piece: some by make.py, the others from what their author has published, see
# `source` in kit.toml. `RAW` is the folder with the unpacked archives. At the top of the engine:
# RAW=.. sh kits/prop/items/art/make.sh
set -e
art=kits/prop/items/art
out=kits/prop/items/assets/models
raw=target/items
mkdir -p "$raw" "$out/food" "$out/wear"
python3 "$art/make.py" "$raw"

model() {
    name=$1 file=$2
    shift 2
    cargo run --release -q -p agentengine-animation --example tidy -- "$file" --out "$out/$name.glb" --ground false \
        --texture 128 --picture webp --one_side true "$@"
}

model food/apple "$raw/apple.glb"
model food/bread "$raw/bread.glb"
for name in boots backpack amulet amulet-stone; do
    model wear/$name "$raw/$name.glb"
done
from="$RAW/KayKit_Restaurant_Bits_1.0_FREE/Assets/gltf"
model food/cheese "$from/food_ingredient_cheese.gltf" --scale 0.4
model food/ham "$from/food_ingredient_ham_cooked.gltf" --scale 0.4
model food/steak "$from/food_ingredient_steak.gltf" --scale 0.4
model food/carrot "$from/food_ingredient_carrot.gltf" --scale 0.4
model food/tomato "$from/food_ingredient_tomato.gltf" --scale 0.4
model food/stew "$from/food_stew.gltf" --scale 0.4
# The hats are those of the persons, so that anybody can wear them without their owners.
hat() {
    cp "kits/character/$2" "$out/wear/$1.glb"
}
hat helmet knight/assets/models/knight-helmet.glb
hat wizard-hat mage/assets/models/mage-hat.glb
hat fur-hat barbarian/assets/models/barbarian-hat.glb
