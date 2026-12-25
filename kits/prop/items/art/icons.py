"""Draws the icons of all things in `assets/items` from their models, and packs them into one picture.

Every thing stands in a cell of the scene `demo/icons.toml`, which this script writes. A picture is taken twice, in front
of black and in front of white. What is different between the two is how much one can see through. From how large each
thing came out follows its size for the next round, so all of them fill their cells.

    cargo build --release -p agentengine-cli
    python3 kits/prop/items/art/icons.py            # Needs Pillow and numpy.
"""
import os
import re
import subprocess
import sys

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
PIECE = os.path.dirname(HERE)
KITS = os.path.dirname(os.path.dirname(PIECE))
TOOL = os.environ.get("AGENTENGINE", os.path.join(os.path.dirname(KITS), "target/release/agentengine"))
SCENE = os.path.join(PIECE, "demo/icons.toml")
WORK = os.path.join(os.path.dirname(KITS), "target/items")
SIDE, COLUMNS, LARGE, FILL = 128, 8, 480, 0.93

# How each thing is turned before the camera, in degrees around X, Y and Z, and then around the line of sight. Long
# things lie across the cell, and what is seen from above leans towards the camera.
LONG, HELD, ABOVE = (0, 25, -45), (0, 30, -40), (28, 30, 0)
TURNS = {
    "axe": (0, 0, -45), "battle-axe": (0, 0, -45), "mace": LONG, "spear": (0, 0, -45), "bow": (90, 0, 0, 45),
    "crossbow": (58, 0, 0, -45), "crystal-staff": (0, 0, -45), "arrows": (0, 0, -45), "bolts": (90, 0, 0, -45),
    "wooden-shield": (0, -22, 0), "round-shield": (0, -22, 0), "kite-shield": (0, -22, 0),
    "tower-shield": (0, -22, 0), "helmet": (8, -28, 0), "wizard-hat": (12, -30, 0), "fur-hat": (6, -28, 0),
    "crown": (16, 20, 0), "boots": (18, 145, 0), "backpack": (12, 25, 0), "amulet": (0, 14, 0), "ruby-ring": (12, 35, 0),
    "emerald-ring": (12, 35, 0), "torch": LONG, "lantern": (8, 30, 0), "pickaxe": (0, 0, -45), "shovel": (0, 25, -45),
    "fishing-rod": (0, 0, -45), "hammer": (0, 0, -45), "coin": (65, 20, 0), "gem": (22, 15, 0),
    "emerald": (70, 25, 10), "crystal": (10, 20, -12), "goblet": (14, 25, 0), "key": (0, 0, 45), "gold-key": (0, 0, 45),
    "apple": (8, 20, 0), "bread": (32, 55, 0), "cheese": (26, 35, 0), "ham": (18, 20, 25), "steak": (52, 20, 0),
    "carrot": (0, 0, -45), "tomato": (16, 20, 0), "stew": (34, 0, 0), "mug": (16, 30, 0), "spellbook": (25, 30, -12),
    "map": (60, 15, 0), "journal": (25, 30, -12),
}
POTION = (8, 0, 14)


def items():
    """Name, prefab and number of all things that are to have an icon, in the order of `order.txt`."""
    folder = os.path.join(PIECE, "assets/items")
    found = {}
    for file in sorted(os.listdir(folder)):
        text = open(os.path.join(folder, file)).read()
        found[file[:-5]] = dict(re.findall(r'^(kind|prefab) = "(.*)"', text, re.M))
    order = open(os.path.join(HERE, "order.txt")).read().split()
    missing = set(order) ^ set(found)
    if missing:
        sys.exit(f"order.txt and assets/items differ: {', '.join(sorted(missing))}")
    return [(name, found[name]) for name in order]


def write(things, place):
    rows = -(-len(things) // COLUMNS)
    text = [f"""# Written by art/icons.py, which takes the icons from it: every thing in a cell of one metre.
[entities.sky]
sky = {{ mood = "studio", sun = [42, 205], ambient = 1, glow = 0, saturation = 1.2, contrast = 1.08, vignette = 0, occlusion = 1, smoothing = "best" }}
[entities.camera]
at = [0, 0, 20]
camera = {{ ortho = {rows}, near = 1, far = 200 }}
[entities.back]                                 # Black for one picture, white for the other.
at = [0, 0, -60]
mesh.box.size = [40, 40, 0.1]
material = {{ color = "#000000", emission = "#000000", shadow = false }}
[entities.edge]                                 # Cold light from behind draws the outline.
at = [6, 6, -6]
light = {{ color = "#bcd4ff", energy = 40, range = 30 }}
"""]
    for index, (name, item) in enumerate(things):
        x, y, scale = place[name]
        column, row = index % COLUMNS, index // COLUMNS
        turn = TURNS.get(name) or (POTION if item["kind"] == "potion" else HELD)
        turn, roll = turn[:3], turn[3] if len(turn) > 3 else 0
        at = [column - COLUMNS / 2 + 0.5 + x, rows / 2 - row - 0.5 + y, 0]
        text.append(f"[entities.{name}]\n")
        text.append("transform = { position = [%.4f, %.4f, %g], rotation = [0, 0, %g], scale = [%.4f, %.4f, %.4f] }\n" %
            (*at, roll, scale, scale, scale))
        text.append("parts.thing.prefab = \"%s\"\nparts.thing.transform.rotation = [%g, %g, %g]\n" % (item["prefab"], *turn))
        text.append("parts.thing.attached.bone = \"\"\n")      # It hangs on nobody here.
        if item["kind"] == "potion":            # Bright glass would leave little of the colour of what is in it.
            text.append("parts.thing.parts.glass.material.color = \"#cfe8ff10\"\n")
    with open(SCENE, "w") as file:
        file.write("".join(text))
    return rows


def take(rows):
    """Both pictures, and what follows from them: colour and how much covers the ground, from 0 to 1."""
    os.makedirs(WORK, exist_ok=True)
    black, white = (os.path.join(WORK, f"icons-{name}.png") for name in ("black", "white"))
    size = f"--size {COLUMNS * LARGE}x{rows * LARGE}"
    script = (f"step 45; shot {black} {size}; set world/back/material/emission #ffffff; "
        f"set world/back/material/energy 20; shot {white} {size}")
    subprocess.run([TOOL, "--timeout", "900", "run", "--scene", "prop/items-icons", script], cwd=KITS, check=True)
    subprocess.run([TOOL, "quit"], cwd=KITS, check=True)
    one, two = (np.asarray(Image.open(path).convert("RGB"), np.float32) / 255 for path in (black, white))
    ground, light = one[2, 2], two[2, 2]
    seen = 1 - ((two - one) / np.maximum(light - ground, 1e-3)).mean(2)
    color = one - ground
    # A flame covers nothing, and shines over what is behind it.
    cover = np.clip(np.maximum(seen, color.max(2)), 0, 1)
    cover[cover < 0.02] = 0
    return np.clip(color / np.maximum(cover, 1e-3)[..., None], 0, 1), cover


def main():
    things = items()
    place = {name: (0.0, 0.0, 0.33) for name, _ in things}
    for _ in range(4):
        rows = write(things, place)
        color, cover = take(rows)
        for index, (name, _) in enumerate(things):
            x, y = index % COLUMNS * LARGE, index // COLUMNS * LARGE
            ys, xs = np.nonzero(cover[y:y + LARGE, x:x + LARGE] > 0.15)
            left, right, top, foot = xs.min(), xs.max() + 1, ys.min(), ys.max() + 1
            grow = FILL * LARGE / max(right - left, foot - top)
            dx, dy, scale = place[name]
            place[name] = (grow * (dx + 0.5 - (left + right) / 2 / LARGE), grow * (dy - 0.5 + (top + foot) / 2 / LARGE),
                scale * grow)
    sheet = Image.new("RGBA", (COLUMNS * SIDE, rows * SIDE))
    for index in range(len(things)):
        x, y = index % COLUMNS * LARGE, index // COLUMNS * LARGE
        a = cover[y:y + LARGE, x:x + LARGE, None]
        cell = np.concatenate([color[y:y + LARGE, x:x + LARGE] * a, a], 2)
        # Colours are weighted by how much they cover, so that no dark edge comes in.
        parts = [Image.fromarray(cell[..., k]).resize((SIDE, SIDE), Image.LANCZOS) for k in range(4)]
        small = np.clip(np.stack([np.asarray(part) for part in parts], 2), 0, 1)
        small[..., :3] = np.clip(small[..., :3] / np.maximum(small[..., 3:], 1e-3), 0, 1)
        sheet.paste(Image.fromarray((small * 255 + 0.5).astype(np.uint8)),
            (index % COLUMNS * SIDE, index // COLUMNS * SIDE))
    out = os.path.join(PIECE, "assets/sprites")
    sheet.save(os.path.join(out, "items.webp"), quality=86, alpha_quality=90, method=6)
    lines = [f"# One picture of each thing in `items`, {SIDE} x {SIDE} pixels, drawn by art/icons.py of `prop/items` from its",
        "# model. In a world: `sprite = { image = \"sprites/items.webp\", frame = \"sword\" }`.",
        f"pixels_per_unit = {SIDE}", "filter = \"smooth\"", "", "[frames]"]
    lines += [f"{name} = [{i % COLUMNS * SIDE}, {i // COLUMNS * SIDE}, {SIDE}, {SIDE}]"
        for i, (name, _) in enumerate(things)]
    with open(os.path.join(out, "items.toml"), "w") as file:
        file.write("\n".join(lines) + "\n")
    sheet.save(os.path.join(WORK, "icons.png"))


main()
