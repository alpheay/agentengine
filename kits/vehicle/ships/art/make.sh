#!/bin/sh
# Makes assets/models/ship from the Ultimate Space Kit of Quaternius: `sh make.sh "ITS FOLDER Vehicles/GLTF"`, in this
# folder.
set -e
from=$1
ship() {
    cargo run --release -q -p agentengine-animation --example tidy -- "$from/$2.gltf" --out "../assets/models/ship/$1.glb" \
        --turn 180 --scale "$3" --ground false --center false --texture 256 --picture webp
}
ship bee Spaceship_BarbaraTheBee 0.8
ship shuttle Spaceship_FernandoTheFlamingo 0.62
ship gunship Spaceship_FinnTheFrog 0.62
ship fighter Spaceship_RaeTheRedPanda 0.62
