#!/bin/sh
# Makes assets/models/space from the Ultimate Space Kit of Quaternius: `sh make.sh "ITS FOLDER Environment/GLTF"`, in
# this folder. A planet becomes about 100 m large, which its rings do not count for, and an asteroid is half a rock.
set -e
from=$1
thing() {
    cargo run --release -q -p agentengine-animation --example tidy -- "$from/$2.gltf" --out "../assets/models/space/$1.glb" \
        --turn 0 --scale "$3" --ground "$4" --texture 256 --picture webp
}
planet() { thing "$1" "$2" "$3" false; }
planet planet-green Planet_1 26
planet planet-desert Planet_2 26
planet planet-moon Planet_3 27
planet planet-giant Planet_6 27
planet planet-ringed Planet_7 36
planet planet-violet Planet_8 27
planet planet-ember Planet_11 18
thing rock-1 Rock_1 1.6 true
thing rock-2 Rock_2 1.9 true
thing rock-3 Rock_3 1.5 true
thing rock-4 Rock_Large_3 0.8 true
