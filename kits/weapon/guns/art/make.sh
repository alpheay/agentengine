#!/bin/sh
# Makes the models of this piece from what their author has published, see `source` in kit.toml. `RAW` is the folder
# with the unpacked archive. At the top of the engine: RAW=.. sh kits/weapon/guns/art/make.sh
set -e
out=kits/weapon/guns/assets/models/guns
from="$RAW/kenney_blaster-kit/Models/GLB format"
# A new name and the file. The barrel looks to -Z. 1.2 suits the large hands of the persons.
model() {
    cargo run --release -q -p agentengine-animation --example tidy -- "$from/$2.glb" --out "$out/$1.glb" --scale 1.2 \
        --ground false --texture 128 --picture webp --one_side true
}

model pistol blaster-b
model hand-cannon blaster-c
model smg blaster-j
model rifle blaster-d
model shotgun blaster-n
model sniper blaster-f
model minigun blaster-p
model launcher blaster-q
model grenade grenade-b
model canister grenade-a
model magazine clip-large
model dart bullet-foam-tip-thick
model target target-large
