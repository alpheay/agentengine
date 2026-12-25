#!/bin/sh
# Makes assets/models/car from Kenney's Car Kit: `sh make.sh "FOLDER WITH THE .glb FILES"`, in this folder.
set -e
from=$1
part=$(mktemp -d)
tidy() {
    cargo run --release -q -p agentengine-animation --example tidy -- "$part/$1.glb" --out "../assets/models/car/$1.glb" \
        --turn 0 --scale 1.5 --merge false --texture 256 --picture webp
}
car() {
    name=$1 file=$2
    shift 2
    python3 -I part.py "$part/$name.glb" "$from/$file.glb" "$@"
    tidy "$name"
}
car racer race
car prototype race-future
car coupe sedan-sports
car police police
car taxi taxi
car pickup truck
car kart kart-oobi -character "oobi=$from/kart-oobi.glb:character" "oodi=$from/kart-oodi.glb:character" \
    "ooli=$from/kart-ooli.glb:character" "oopi=$from/kart-oopi.glb:character" "oozi=$from/kart-oozi.glb:character"
rm -r "$part"
