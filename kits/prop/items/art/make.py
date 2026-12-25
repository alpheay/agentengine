"""Makes the raw models of this piece that are from here: an apple, a loaf of bread, boots, a backpack and an amulet.
`make.sh` calls it: `make.py FOLDER`. The meshes are made with `shapes.py` of `prop/treasure`."""
import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../treasure/art"))
from shapes import TAU, Shape, save

out = sys.argv[1]


def apple():
    # Five soft bumps, stronger at the foot, as an apple has them.
    def bend(p):
        x, y, z = p
        turn = math.atan2(x, z)
        r = 1 + 0.045 * math.cos(turn * 5) * (0.35 + max(0.0, 0.1 - y) * 4)
        return x * r, y, z * r

    skin = [(0, -0.062), (0.022, -0.082), (0.05, -0.084), (0.078, -0.058), (0.1, -0.012), (0.104, 0.028),
        (0.088, 0.062), (0.056, 0.079), (0.026, 0.07), (0, 0.05)]
    red = "#d63f34"
    shape = Shape().lathe(skin, [red] * 8 + ["#b98a3c"], 20, 60, bend)
    shape.tube([(0, 0.048, 0), (0.004, 0.08, 0.002), (0.018, 0.108, 0.004)], [0.007, 0.006, 0.008], "#6b4526", 6)
    # A leaf with a fold in the middle, seen from both sides.
    a, b, c, d = (0.008, 0.088, 0.003), (0.05, 0.116, 0.03), (0.098, 0.106, 0.008), (0.054, 0.114, -0.03)
    m = (0.052, 0.101, 0.001)
    for one, two in ((a, b), (b, c), (c, d), (d, a)):
        shape.face([one, two, m], "#5f9e3a").face([two, one, m], "#4c8330")
    return shape


def bread():
    """A round loaf that is longer than wide, with three cuts across."""
    shape, n, sides = Shape(), 26, 16
    crust, dark, crumb = "#c98540", "#a9662b", "#f0cf92"
    rings, colors = [], []
    for i in range(n + 1):
        t = i / n * 2 - 1
        wide = math.sqrt(max(0.0, 1 - abs(t) ** 2.6))
        ring = []
        # A cut runs a little slanted, so it has moved on at the other side.
        for k in range(sides):
            turn = TAU * k / sides
            x, y = math.sin(turn) * 0.098 * wide, math.cos(turn) * 0.076 * wide
            y = y if y > 0 else y * 0.55
            z = t * 0.19 + x * 0.32 * (1 - abs(t))
            ring.append((x, y, z))
        rings.append(ring if wide > 1e-3 else [(0, 0, t * 0.19)])
    for i in range(n):
        cut = i % 7 in (5, 6) and 3 < i < n - 3
        low, high = rings[i], rings[i + 1]
        for k in range(sides):
            j = (k + 1) % sides
            top = (k + 0.5) / sides
            top = min(top, 1 - top)
            color = crumb if cut and top < 0.2 else crust if top < 0.3 else dark
            if len(low) == 1:
                shape.face([low[0], high[k], high[j]], color, 60)
            elif len(high) == 1:
                shape.face([low[j], low[k], high[0]], color, 60)
            else:
                shape.face([low[k], high[k], high[j], low[j]], color, 60)
    return shape


def oval(wide, long, height, sides, at=(0, 0), tip=0.0):
    """A ring that is longer than wide. `tip` makes its front, at -Z, narrower."""
    ring = []
    for k in range(sides):
        turn = TAU * k / sides
        x, z = math.sin(turn) * wide, math.cos(turn) * long
        ring.append((at[0] + x * (1 - tip * max(0.0, -z / long)), height, at[1] + z))
    return ring


def boot(side):
    """One boot whose toes look to -Z. `side` is -1 for the left one."""
    shape, n = Shape(), 14
    skin, dark, sole, cuff, metal = "#9a5f34", "#7c4826", "#4a3120", "#d9b27c", "#e8b23c"
    # The foot, from the sole to the instep.
    rings = [oval(0.062, 0.128, 0.0, n, (0, -0.035), 0.12), oval(0.068, 0.136, 0.012, n, (0, -0.037), 0.12),
        oval(0.068, 0.136, 0.03, n, (0, -0.037), 0.12), oval(0.062, 0.128, 0.034, n, (0, -0.035), 0.12),
        oval(0.064, 0.126, 0.06, n, (0, -0.032), 0.14), oval(0.06, 0.108, 0.092, n, (0, -0.016), 0.16),
        oval(0.056, 0.076, 0.122, n, (0, 0.012), 0.1), oval(0.054, 0.06, 0.155, n, (0, 0.024)),
        oval(0.058, 0.062, 0.215, n, (0, 0.026)), oval(0.064, 0.068, 0.25, n, (0, 0.026))]
    shape.rings(rings, [sole, sole, sole, dark, skin, skin, skin, skin, skin], 55)
    shape.face(rings[0][::-1], sole)
    # The cuff is folded down.
    fold = [oval(0.066, 0.07, 0.222, n, (0, 0.026)), oval(0.075, 0.079, 0.226, n, (0, 0.026)),
        oval(0.077, 0.081, 0.262, n, (0, 0.026)), oval(0.068, 0.072, 0.272, n, (0, 0.026)),
        oval(0.052, 0.056, 0.262, n, (0, 0.026)), oval(0.048, 0.052, 0.2, n, (0, 0.026))]
    shape.rings(fold, [cuff, cuff, cuff, cuff, dark], 40).face(fold[-1], dark)
    # A strap with a buckle.
    strap = [oval(0.058, 0.066, 0.135, n, (0, 0.021)), oval(0.064, 0.072, 0.137, n, (0, 0.021)),
        oval(0.064, 0.072, 0.158, n, (0, 0.022)), oval(0.056, 0.064, 0.16, n, (0, 0.023))]
    shape.rings(strap, dark, 40)
    return shape.box((0.012, 0.032, 0.032), metal, (side * 0.064, 0.148, 0.02), 0.004)


def boots():
    return Shape().add(boot(-1), (-0.082, 0, 0.01), (0, 8, 0)).add(boot(1), (0.082, 0, -0.01), (0, -8, 0))


def backpack():
    """A leather pack with a flap, two pockets and a rolled blanket. Its back, at -Z, lies on whoever carries it."""
    shape = Shape()
    skin, dark, light, metal = "#a0673a", "#74441f", "#bd8450", "#e8b23c"
    shape.box((0.36, 0.38, 0.19), skin, (0, 0.2, 0.0), 0.045)
    shape.box((0.385, 0.15, 0.225), dark, (0, 0.345, 0.008), 0.04)
    shape.box((0.2, 0.15, 0.08), light, (0, 0.12, 0.115), 0.022)
    shape.box((0.21, 0.05, 0.09), dark, (0, 0.187, 0.118), 0.016)
    for side in (-1, 1):
        shape.box((0.075, 0.17, 0.12), light, (side * 0.2, 0.11, 0.0), 0.022)
        shape.box((0.034, 0.2, 0.02), light, (side * 0.105, 0.31, 0.122), 0.006)
        shape.box((0.052, 0.04, 0.024), metal, (side * 0.105, 0.245, 0.126), 0.007)
        # The straps that go over the shoulders.
        shape.tube([(side * 0.11, 0.37, -0.09), (side * 0.13, 0.32, -0.14), (side * 0.14, 0.2, -0.15),
            (side * 0.14, 0.09, -0.12), (side * 0.13, 0.05, -0.08)], 0.017, dark, 6)
    roll, red, pale = 0.068, "#b8433a", "#e9cfa0"
    ends = [[(x, 0.475 + math.sin(TAU * k / 12) * r, 0.01 + math.cos(TAU * k / 12) * r) for k in range(12)]
        for x, r in ((-0.225, 0.02), (-0.23, 0.05), (-0.215, roll), (0.215, roll), (0.23, 0.05), (0.225, 0.02))]
    shape.rings(ends, [pale, pale, red, pale, pale], 40).face(ends[0][::-1], red).face(ends[-1], red)
    for side in (-1, 1):
        belt = [[(side * 0.105 + x, 0.475 + math.sin(TAU * k / 12) * 0.076, 0.01 + math.cos(TAU * k / 12) * 0.076)
            for k in range(12)] for x in (-0.016, 0.016)]
        shape.rings(belt, dark, 40).face(belt[0][::-1], dark).face(belt[1], dark)
    return shape


def amulet():
    """A chain of gold with a setting. The stone in it is `treasure/gem`."""
    shape = Shape()
    gold, dark = "#f7b83a", "#c9822a"
    chain = []
    for k in range(18):
        turn = math.radians(24 + 312 * k / 17)
        chain.append((math.sin(turn) * 0.125, -math.cos(turn) * 0.17, 0.012 * math.cos(turn * 2)))
    for k, (one, two) in enumerate(zip(chain, chain[1:])):
        shape.tube([one, two], 0.0105 if k % 2 else 0.0075, gold if k % 2 else dark, 6)
    rim = [(math.sin(TAU * k / 14) * 0.052, -0.2 + math.cos(TAU * k / 14) * 0.058, 0.0) for k in range(14)]
    shape.tube(rim, 0.013, gold, 6, True)
    back = [(x, y, -0.008) for x, y, _ in rim]
    shape.face(back, dark).face(back[::-1], dark)
    for turn in (0, 90, 180, 270):
        a = math.radians(turn + 45)
        shape.box((0.018, 0.018, 0.02), gold, (math.sin(a) * 0.046, -0.2 + math.cos(a) * 0.051, 0.012), 0.004)
    return shape


def stone():
    """Its stone, which the scene gives a colour."""
    n = 14
    rings = [[(math.sin(TAU * k / n) * 0.044 * s, -0.2 + math.cos(TAU * k / n) * 0.05 * s, z) for k in range(n)]
        for s, z in ((1, 0.0), (0.92, 0.018), (0.6, 0.03))]
    return Shape().rings(rings, "#ffffff", 30).face(rings[-1][::-1], "#ffffff").face(rings[-1], "#ffffff")


for make in (apple, bread, boots, backpack, amulet):
    save(os.path.join(out, make.__name__ + ".glb"), make())
save(os.path.join(out, "amulet-stone.glb"), stone(), plain=True)
