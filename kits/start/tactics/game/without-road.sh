#!/bin/sh
# Takes the road out of this game: its files, and all lines that are marked with ROAD. What stays is a game of single
# battles: `assets/menus.toml` names them. `ANOTHER-GAME.md` says what comes next.
set -e
cd "$(dirname "$0")"
rm -rf src/road.rs src/dice.rs assets/road.toml assets/gifts assets/prefabs/thing/lantern-dark.toml
for file in src/*.rs assets/*.toml assets/battles/*.toml AGENTS.md ANOTHER-GAME.md; do
    sed -e '/ROAD {/,/ROAD }/d' -e '/ ROAD$/d' -e 's/^# ALONE //' -e 's,^// ALONE ,,' "$file" >"$file.new"
    mv "$file.new" "$file"
done
rm without-road.sh
