"""Makes the raw models of this piece that are from here, the stand for things to pick up, and the movements of the
chest. `make.sh` calls it: `make.py FOLDER CHEST..`. Each CHEST is a file of its author with a node for the lid."""
import json
import math
import os
import struct
import sys

import shapes
from shapes import TAU, Shape

out, chests = sys.argv[1], sys.argv[2:]
GOLD, DARK, PALE = "#f7b83a", "#c9822a", "#ffdc7a"
RED, BLUE, GREEN = "#d8383f", "#3b7fd9", "#3fae5a"


def ring(radius, height, count, half=False, wide=1.0):
    turn = [TAU * (i + (0.5 if half else 0)) / count for i in range(count)]
    return [(radius * wide * math.sin(a), height, radius * math.cos(a)) for a in turn]


def zigzag(shape, low, high, color, soft=0):
    """Triangles between two rings of which one is turned by half a step. Which one it is, their first points say."""
    n = len(low)
    ahead = math.atan2(high[0][0], high[0][2]) > math.atan2(low[0][0], low[0][2]) + 1e-6
    for i in range(n):
        k = (i + 1) % n
        if ahead:
            shape.face([low[i], low[k], high[i]], color, soft).face([low[k], high[k], high[i]], color, soft)
        else:
            shape.face([low[i], high[k], high[i]], color, soft).face([low[i], low[k], high[k]], color, soft)
    return shape


def brilliant(r, color):
    """The cut that everybody draws: a flat top, a narrow edge and a point below."""
    shape, n = Shape(), 8
    top, star, belt = ring(r * 0.52, r * 0.42, n), ring(r * 0.8, r * 0.24, n, True), ring(r, r * 0.05, n)
    edge, foot = ring(r, -r * 0.03, n), ring(r * 0.55, -r * 0.45, n, True)
    zigzag(shape, belt, star, color)
    zigzag(shape, star, top, color)
    shape.face(top, color).rings([edge, belt], color, 0)
    zigzag(shape, foot, edge, color)
    return shape.rings([[(0, -r * 0.92, 0)], foot], color, 0)


def steps(w, h, d, color):
    """A long stone with cut corners and steps."""

    def slab(s, y):
        x, z, c = w / 2 * s, h / 2 * s - (1 - s) * (h - w) / 2 * 0.4, w * 0.2 * s
        return [(-x + c, y, z), (x - c, y, z), (x, y, z - c), (x, y, -z + c), (x - c, y, -z), (-x + c, y, -z),
            (-x, y, -z + c), (-x, y, z - c)]

    rings = [slab(0.25, -d * 0.62), slab(0.62, -d * 0.4), slab(1, -d * 0.04), slab(1, d * 0.05), slab(0.84, d * 0.24),
        slab(0.62, d * 0.34)]
    return Shape().rings(rings, color, 0).face(rings[-1], color).face(rings[0][::-1], color)


def spike(r, h, color, lean=0.0):
    """A grown crystal with six sides."""
    top = [(x + lean * 0.5, y, z) for x, y, z in ring(r, h * 0.72, 6)]
    low, belly = ring(r * 0.72, 0, 6), ring(r * 1.06, h * 0.22, 6)
    return Shape().rings([low, belly, top, [(lean + r * 0.2, h, r * 0.1)]], color, 0).face(low[::-1], color)


def ball(r, color, sides=8):
    outline = [[r * math.sin(math.pi * i / 5), -r * math.cos(math.pi * i / 5)] for i in range(6)]
    return Shape().lathe(outline, color, sides, 80)


def crown():
    shape, n = Shape(), 16
    outer = [ring(0.235, 0, n), ring(0.245, 0.02, n), ring(0.24, 0.035, n), ring(0.25, 0.1, n), ring(0.262, 0.115, n),
        ring(0.258, 0.13, n)]
    high = [0.27 if i % 4 == 0 else 0.155 if i % 2 else 0.215 for i in range(n)]
    tips = [(x * (0.27 + 0.13 * (y - 0.13)) / 0.27, y, z * (0.27 + 0.13 * (y - 0.13)) / 0.27) for (x, _, z),
        y in zip(ring(0.27, 0, n), high)]
    shape.rings(outer, [DARK, PALE, GOLD, DARK, PALE], 40).rings([outer[-1], tips], GOLD, 40)
    inside = [tuple(v * 0.93 if k != 1 else v for k, v in enumerate(p)) for p in tips]
    shape.rings([tips, inside], PALE, 0).rings([inside, ring(0.225, 0.1, n), ring(0.215, 0, n), outer[0]], DARK, 40)
    for i in range(0, n, 2):
        x, y, z = tips[i]
        shape.add(ball(0.026 if i % 4 == 0 else 0.018, PALE, 7), (x, y + 0.012, z))
        a = TAU * i / n
        stone = brilliant(0.034 if i % 4 == 0 else 0.024, RED if i % 4 == 0 else BLUE)
        shape.add(stone, (0.243 * math.sin(a), 0.067, 0.243 * math.cos(a)), (90, math.degrees(a), 0))
    cap = [[0.218, 0.06], [0.215, 0.13], [0.17, 0.2], [0.09, 0.235], [0, 0.245]]
    return shape.lathe(cap, "#a82a3c", n, 60)


def bag():
    def lumps(p):
        a, y = math.atan2(p[0], p[2]), p[1]
        r = 1 + (0.05 * math.sin(3 * a + 1) + 0.035 * math.sin(5 * a)) * (1 - abs(y - 0.12) / 0.2 if y < 0.3 else 0)
        folds = 1 + (0.14 * math.cos(6 * a) if y > 0.33 else 0.05 * math.cos(6 * a) if y > 0.25 else 0)
        return p[0] * r * folds, y + (0.02 * math.cos(6 * a) if y > 0.37 else 0), p[2] * r * folds

    cloth, shade = "#b98552", "#8a5c36"
    outline = [[0, 0], [0.12, 0.0], [0.175, 0.04], [0.195, 0.1], [0.18, 0.17], [0.135, 0.23], [0.075, 0.28],
        [0.06, 0.3], [0.075, 0.34], [0.115, 0.385], [0.1, 0.385], [0.05, 0.33], [0, 0.32]]
    shape = Shape().lathe(outline, [cloth] * 9 + [shade] * 3, 18, 65, lumps)
    shape.tube([(0.068 * math.sin(TAU * i / 12), 0.3 + 0.004 * math.cos(2 * TAU * i / 12),
        0.068 * math.cos(TAU * i / 12)) for i in range(12)], 0.013, "#e8d2a0", 6, True)
    shape.tube([(0.02, 0.298, -0.078), (0.045, 0.27, -0.105), (0.04, 0.225, -0.15)], [0.01, 0.009, 0.011], "#e8d2a0", 5)
    shape.tube([(-0.02, 0.298, -0.078), (-0.04, 0.265, -0.11), (-0.055, 0.215, -0.158)], [0.01, 0.009, 0.011],
        "#e8d2a0", 5)
    coin = Shape().lathe([[0, 0], [0.058, 0], [0.062, 0.008], [0.058, 0.016], [0.046, 0.016], [0.044, 0.011],
        [0, 0.011]], [DARK, GOLD, PALE, PALE, DARK, GOLD], 12, 30)
    return shape.add(coin, (0, 0.105, -0.183), (-96, 0, 0))


def goblet():
    outline = [[0, 0], [0.085, 0], [0.09, 0.012], [0.07, 0.026], [0.03, 0.04], [0.02, 0.07], [0.034, 0.088],
        [0.034, 0.1], [0.02, 0.118], [0.03, 0.135], [0.075, 0.16], [0.098, 0.2], [0.102, 0.26], [0.108, 0.29],
        [0.106, 0.3], [0.096, 0.298], [0.09, 0.25], [0, 0.245]]
    colors = [DARK, PALE, GOLD, GOLD, DARK, PALE, PALE, PALE, DARK, GOLD, GOLD, GOLD, PALE, PALE, PALE, DARK, "#7a2438"]
    shape = Shape().lathe(outline, colors, 14, 45)
    for i in range(7):
        a = TAU * i / 7
        shape.add(brilliant(0.021, [RED, BLUE, GREEN][i % 3] if i < 6 else BLUE),
            (0.099 * math.sin(a), 0.222, 0.099 * math.cos(a)), (90, math.degrees(a), 0))
    return shape


def band():
    n = 18
    shape = Shape().tube([(0.068 * math.sin(TAU * i / n), 0.082 + 0.068 * math.cos(TAU * i / n), 0) for i in range(n)],
        0.014, GOLD, 8, True)
    shape.add(Shape().lathe([[0.016, 0], [0.036, 0.018], [0.046, 0.034], [0.036, 0.034], [0, 0.03]],
        [DARK, PALE, PALE, DARK], 8, 40), (0, 0.155, 0))
    return shape


def coin():
    """One to look at, with a star on both sides."""
    half = Shape().lathe([[0.15, 0.018], [0.15, 0.03], [0.14, 0.037], [0.118, 0.037], [0.11, 0.03], [0, 0.03]],
        [GOLD, PALE, PALE, DARK, GOLD], 14, 30)
    points = [((0.085 if i % 2 == 0 else 0.036) * math.sin(TAU * i / 10), 0.0302,
        (0.085 if i % 2 == 0 else 0.036) * math.cos(TAU * i / 10)) for i in range(10)]
    for i in range(10):
        half.face([(0, 0.04, 0), points[i], points[(i + 1) % 10]], PALE)
    return Shape().add(half, (0, 0, 0)).add(half, (0, 0.036, 0), (180, 0, 0))


def heap(coins):
    """Coins at (place, turn), each with its rim but nothing below."""
    shape = Shape()
    one = Shape().lathe([[0.15, 0], [0.15, 0.029], [0.136, 0.036], [0.112, 0.036], [0, 0.03]],
        [DARK, PALE, GOLD, GOLD], 10, 30)
    for at, turn in coins:
        shape.add(one, at, turn)
    return shape


def dice(seed=7):
    """The same numbers on every computer."""
    while True:
        seed = (seed * 1103515245 + 12345) % 2 ** 31
        yield seed / 2 ** 31


roll = dice()


def near(size):
    return (next(roll) * 2 - 1) * size


def stacks():
    coins = []
    for x, z, high in ((0.0, 0.08, 6), (0.27, -0.12, 4), (-0.24, -0.15, 3)):
        coins += [((x + near(0.018), 0.036 * i, z + near(0.018)), (0, near(180), 0)) for i in range(high)]
    coins += [((0.34, 0, 0.24), (0, 20, 0)), ((-0.33, 0, 0.2), (0, 50, 0)), ((-0.2, 0.035, 0.27), (-14, 0, 9))]
    return heap(coins)


def mound():
    shape = Shape().lathe([[0.6, 0], [0.45, 0.13], [0.27, 0.27], [0.1, 0.37], [0, 0.4]], DARK, 12, 60)
    coins = []
    for i in range(52):
        far, a = 0.66 * math.sqrt((i + 0.5) / 52), 2.39996 * i
        slope = 38 if far > 0.12 else 6
        x, z = far * math.sin(a), far * math.cos(a)
        lean = slope + near(13) if far < 0.6 else near(5)
        # Turned around the level line below it, so that it lies on the slope.
        y = max(0.42 * (1 - far / 0.62), 0) + (0.012 if far < 0.6 else 0)
        coins.append(((x, y, z), (lean, math.degrees(a), 0)))
    return shape.add(heap(coins))


def filling():
    """What lies in the chest, a little higher than its rim, and low enough for the lid."""
    w, d = 0.53, 0.39
    shape = Shape().face([(-w, 0.34, d), (w, 0.34, d), (w, 0.34, -d), (-w, 0.34, -d)], DARK)
    coins = []
    for i in range(34):
        x, z = ((i * 0.618034) % 1 * 2 - 1) * 0.42, ((i + 0.5) / 34 * 2 - 1) * 0.28
        y = 0.36 + 0.17 * (1 - (x / 0.55) ** 2) * (1 - (z / 0.42) ** 2) + near(0.012)
        coins.append(((x, y, z), (z * 70 + near(12), 0, -x * 45 + near(12))))
    shape.add(heap(coins))
    shape.add(brilliant(0.085, RED), (0.2, 0.585, 0.06), (25, 0, -20)).add(brilliant(0.07, BLUE), (-0.27, 0.56, -0.04),
        (-20, 0, 25))
    return shape.add(steps(0.11, 0.16, 0.09, GREEN), (-0.02, 0.6, -0.12), (20, 40, 10))


def flask(glass, wine, neck, top):
    """The glass, what is in it, and the cork with its string. `neck` is its radius, and `top` the height of its rim."""
    sides = 14
    rim = [[neck, top - 0.055], [neck, top - 0.02], [neck + 0.014, top - 0.016], [neck + 0.014, top - 0.003],
        [neck, top]]
    shell = Shape().lathe([[0, 0]] + glass + rim, "#ffffff", sides, 45)
    drink = Shape().lathe([[0, wine[0][1]]] + wine + [[0, wine[-1][1]]], "#ffffff", sides, 45)
    cork = Shape().lathe([[0, top - 0.03], [neck - 0.007, top - 0.03], [neck - 0.003, top + 0.002],
        [neck + 0.004, top + 0.004], [neck + 0.002, top + 0.034], [neck - 0.006, top + 0.04], [0, top + 0.04]],
        ["#a8713f"] * 4 + ["#c99258"] * 2, 10, 40)
    n = 12
    cord = [((neck + 0.004) * math.sin(TAU * i / n), top - 0.036,
        (neck + 0.004) * math.cos(TAU * i / n)) for i in range(n)]
    cork.tube(cord, 0.007, "#e8d2a0", 5, True)
    cork.tube([(0, top - 0.036, -neck - 0.004), (0.012, top - 0.06, -neck - 0.016),
        (0.01, top - 0.085, -neck - 0.024)], 0.006, "#e8d2a0", 5)
    return {"": cork, "-glass": shell, "-drink": drink}


PLAIN = "#ffffff"
plain = {
    "gem": brilliant(0.15, PLAIN),
    "emerald": steps(0.2, 0.28, 0.16, PLAIN),
    "crystal": spike(0.075, 0.34, PLAIN).add(spike(0.05, 0.22, PLAIN), (0.075, 0, 0.02),
        (6, 0, -24)).add(spike(0.045, 0.18, PLAIN), (-0.07, 0, -0.03), (-10, 40, 22)).add(spike(0.035, 0.13, PLAIN),
        (0, 0, -0.075), (-28, 0, 0)),
    "ring-gem": brilliant(0.04, PLAIN),
}
round_flask = flask([[0.055, 0], [0.092, 0.02], [0.115, 0.055], [0.12, 0.09], [0.11, 0.13], [0.08, 0.165],
    [0.048, 0.185]], [[0.05, 0.012], [0.082, 0.028], [0.103, 0.06], [0.108, 0.09], [0.101, 0.122]], 0.036, 0.25)
tall_flask = flask([[0.1, 0], [0.112, 0.012], [0.11, 0.03], [0.05, 0.2]],
    [[0.092, 0.012], [0.099, 0.02], [0.098, 0.032], [0.063, 0.13]], 0.034, 0.28)
vial = flask([[0.03, 0], [0.05, 0.015], [0.056, 0.04], [0.056, 0.2]],
    [[0.028, 0.012], [0.043, 0.024], [0.046, 0.044], [0.046, 0.15]], 0.034, 0.26)
painted = {"crown": crown(), "bag": bag(), "goblet": goblet(), "ring": band(), "coin": coin(), "coins": stacks(),
    "many-coins": mound(), "chest-coins": filling()}
for name, parts in {"potion": round_flask, "potion-tall": tall_flask, "potion-small": vial}.items():
    painted[name] = parts.pop("")
    plain |= {name + key: shape for key, shape in parts.items()}
for name, shape in painted.items():
    shapes.save(f"{out}/{name}.glb", shape)
for name, shape in plain.items():
    shapes.save(f"{out}/{name}.glb", shape, plain=True)


def turned(degrees, axis=0):
    turn = [0.0, 0.0, 0.0, math.cos(math.radians(degrees) / 2)]
    turn[axis] = math.sin(math.radians(degrees) / 2)
    return turn


def move(file, clips):
    """Put clips into a glTF file: for each a list of (node, path, [(seconds, value), ..]). Returns their numbers."""
    data = b""
    file["animations"] = []
    for clip, tracks in clips.items():
        channels, samplers = [], []
        for node, path, keys in tracks:
            first = len(file["accessors"])
            form = {"rotation": "4f", "translation": "3f"}[path]
            for kind, values, form in (("SCALAR", [(t,) for t, _ in keys], "f"),
                (f"VEC{form[0]}", [v for _, v in keys], form)):
                raw = b"".join(struct.pack("<" + form, *v) for v in values)
                view = {"buffer": len(file["buffers"]), "byteOffset": len(data), "byteLength": len(raw)}
                file["bufferViews"].append(view)
                more = {"min": [keys[0][0]], "max": [keys[-1][0]]} if kind == "SCALAR" else {}
                at = {"bufferView": len(file["bufferViews"]) - 1, "componentType": 5126, "count": len(keys),
                    "type": kind}
                file["accessors"].append(at | more)
                data += raw
            channels.append({"sampler": len(samplers), "target": {"node": node, "path": path}})
            samplers.append({"input": first, "output": first + 1})
        file["animations"].append({"name": clip, "channels": channels, "samplers": samplers})
    return data


# When, in seconds, and how far the lid stands open, in degrees.
wide = -108.0
moves = {
    "shut": [(0, 0), (0.1, 0)],
    "opened": [(0, wide), (0.1, wide)],
    "open": [(0, 0), (0.07, 0), (0.13, -4), (0.2, -12), (0.28, -34), (0.36, -68), (0.44, -98), (0.5, -113),
        (0.56, -117),
             (0.64, -112), (0.72, -105.5), (0.8, -107), (0.9, wide)],
    "close": [(0, wide), (0.1, -110), (0.2, -101), (0.3, -76), (0.38, -44), (0.45, -11), (0.48, 0), (0.53, -7),
        (0.58, -8),
              (0.64, 0), (0.68, -2), (0.72, 0), (0.8, 0)],
    "locked": [(0, 0), (0.05, -5), (0.1, 0), (0.14, -6), (0.19, 0), (0.23, -4), (0.27, 0), (0.4, 0)],
}
for path in chests:
    folder, name = os.path.split(path)
    with open(path) as source:
        file = json.load(source)
    lid = next(i for i, node in enumerate(file["nodes"]) if node["name"].endswith("_lid"))
    data = move(file, {clip: [(lid, "rotation", [(t, turned(a)) for t, a in keys])] for clip, keys in moves.items()})
    file["buffers"].append({"uri": name + ".moves", "byteLength": len(data)})
    with open(f"{out}/{name}.moves", "wb") as target:
        target.write(data)
    for part in file["buffers"][:-1] + file["images"]:
        with open(os.path.join(folder, part["uri"]), "rb") as source, open(f"{out}/{part['uri']}", "wb") as target:
            target.write(source.read())
    with open(f"{out}/{name}", "w") as target:
        json.dump(file, target)

# The stand: one bone that turns and rises, and on it places with the names that things for persons know.
places = {"handslot.r": turned(-18, 2), "handslot.l": turned(18, 2), "chest": turned(0), "head": turned(0)}
file = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "accessors": [], "bufferViews": [],
    "buffers": []}
file["nodes"] = [{"name": "turn", "translation": [0, 0.7, 0], "children": [1, 2, 3, 4]}]
file["nodes"] += [{"name": name, "rotation": turn} for name, turn in places.items()]


def height(values):
    return 0, "translation", [(t, (0.0, y, 0.0)) for t, y in values]


def circle(seconds, rounds, start=0.0, ease=lambda t: t):
    steps = 8 * rounds
    return 0, "rotation", [(seconds * i / steps,
        turned(start + 360 * rounds * ease(i / steps), 1)) for i in range(steps + 1)]


wave = [(3.0 * i / 12, 0.7 + 0.07 * math.sin(TAU * i / 12)) for i in range(13)]
clips = {
    "turn": [circle(3.0, 1), height(wave)],
    "appear": [circle(0.7, 2, 0, lambda t: 1 - (1 - t) ** 2), height([(0, 0.1), (0.08, 0.35), (0.18, 0.78), (0.28,
        0.98), (0.36, 1.02), (0.46, 0.92), (0.58, 0.74), (0.7, 0.7)])],
    "take": [circle(0.4, 2, 0, lambda t: t * t), height([(0, 0.7), (0.06, 0.64), (0.12, 0.68), (0.2, 0.95),
        (0.3, 1.45), (0.4, 1.7)])],
}
data = move(file, clips)
file["buffers"].append({"byteLength": len(data)})
shapes.write(f"{out}/pickup.glb", file, data)
