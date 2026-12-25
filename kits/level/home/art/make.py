"""Makes the models, pictures and prefabs of `level/home`. See `level/nature/art/pack.py` for what it needs.

    python3 make.py RAW [NAME ..]     RAW holds the folders of the packs as they were downloaded

Walls, floors, the bath and some furniture are drawn here. The rest comes from two packs, whose figures look to +Z: here
everything looks to -Z, and what hangs on a wall has its back at the origin.
"""
import math
import pathlib
import random
import sys

HERE = pathlib.Path(__file__).resolve()
sys.path.insert(0, str(HERE.parents[2] / "nature/art"))
import pack  # noqa: E402
from pack import Palette, Runs, Shape, Thing, drawn, load  # noqa: E402

PIECE = HERE.parent.parent
RAW = pathlib.Path(sys.argv[1])
WANTED = sys.argv[2:]

COLORS = {
    # Of the house. The first ones are what a `look` changes.
    "paper": ("#f3e3c6", "#f1dfc0", "#e9d2ae"),
    "panel": ("#7fb59b", "#74ab91", "#5d9580"),
    "sofa": ("#ffd766", "#fbb24a", "#ef8437"),
    "cover": ("#8fd2ea", "#66a9dc", "#4272bd"),
    "cushion": ("#8fd2ea", "#66a9dc", "#4272bd"),
    "rug": ("#e8785a", "#d8644e", "#a9433f"),
    "rug-light": ("#f7dcae", "#efcb95", "#cfa06b"),
    "carpet": ("#cf7a6b", "#c56f62", "#b05d55"),
    "curtain": ("#f29a76", "#e67c60", "#c05a4c"),
    "siding": ("#b9d0d6", "#a6c1ca", "#8aa8b4"), "groove": ("#7d98a3", "#718c98", "#5f7a87"),
    "door": ("#4fa7a6", "#35878c", "#246371"),
    "trim": ("#ffffff", "#f6f3ec", "#d9d2c6"),
    "roof": ("#8f7f86", "#85767d", "#776970"),
    "cut": ("#6d5b62", "#64535b", "#574850"),
    "foundation": ("#b9b1a9", "#99918d", "#7a7274"),
    "plaster": ("#fbf7ee", "#f5efe2", "#ece3d2"),
    "plank": ("#d69c66", "#cd915c", "#c08350"),
    "plank-b": ("#cb8f5a", "#c28451", "#b47646"),
    "plank-c": ("#dfa871", "#d79e66", "#c98f58"),
    "gap": ("#8a5638", "#7f4e33", "#73452d"),
    "tile": ("#fbf8f1", "#f3eee4", "#e6ded0"),
    "tile-dark": ("#6d9f9a", "#639690", "#548580"),
    "bath-tile": ("#dcefF5".lower(), "#cde6ef", "#b5d5e2"),
    "brick": ("#d98a6a", "#bf6a52", "#8e4742"),
    "stone": ("#c9c4bd", "#a7a19e", "#7d7779"),
    # Of the furniture.
    "wood": ("#bd7a58", "#a5614a", "#7f3f30"),
    "wood-light": ("#cf8d65", "#bb7656", "#9a5642"),
    "birch": ("#ecd0a2", "#dcb27e", "#c99462"),
    "white": ("#ffffff", "#eef2f4", "#bcc8ce"),
    "enamel": ("#ffffff", "#f0f4f6", "#c3d0d8"),
    "sheet": ("#ffffff", "#eaf0f3", "#b8c5cd"),
    "metal": ("#b9c5cb", "#87939b", "#59646a"),
    "metal-dark": ("#646b70", "#50575c", "#3a4045"),
    "brass": ("#ffe08a", "#e8b04a", "#ac6f30"),
    "black": ("#3b4046", "#2a2d33", "#1b1c21"),
    "shade": ("#fff6e2", "#fbe9c8", "#efcf9e"),
    "pot": ("#ef8a4c", "#cc6239", "#8d3a2a"),
    "leaf": ("#a9d24a", "#58ae52", "#1f8a58"),
    "leaf-light": ("#d3e06a", "#6cbf74", "#2a8f92"),
    "glass": ("#c4ecf8", "#79c9e8", "#4793bb"),
    "counter": ("#f0a05a", "#d97c40", "#a5492f"),
    "red": ("#ff7a5a", "#e5423f", "#a02238"),
    "mint": ("#76e6c2", "#38b397", "#167a72"),
    "blue": ("#8fd2ea", "#5f9ed8", "#3f6cb8"),
    "yellow": ("#ffe07a", "#fbbb4a", "#ea8a38"),
    "green": ("#a6d46a", "#66b257", "#348650"),
    "cheese": ("#fff0a0", "#ffd65c", "#fbb93a"),
    "carrot": ("#ffb64e", "#f8842f", "#dd5226"),
    "meat": ("#f28080", "#d1434a", "#97283d"),
    "meat-raw": ("#ffb9b2", "#f77d80", "#e04a5c"),
    "tomato": ("#ff7350", "#dc4038", "#a01c48"),
    "lettuce": ("#e4e663", "#b9c23c", "#83942a"),
    "bread": ("#fbd68a", "#dba048", "#a9652d"),
    "cream": ("#ffffff", "#f3e4d2", "#d6b28c"),
    "flesh": ("#ffe2bd", "#e6a571", "#c36a43"),
    "water": ("#b4ecf6", "#74cfe6", "#4ba6cf"),
    "sky": ("#bfe7f7", "#a9dcf3", "#8fcdec"),
}


def kind(**colors):
    # The gaps between boards are a darker shade of them.
    dark = [round(int(colors["siding"][2][i:i + 2], 16) * 0.76) for i in (1, 3, 5)]
    colors["groove"] = ("#{:02x}{:02x}{:02x}".format(*dark),) * 3
    return {name.replace("_", "-"): run for name, run in colors.items()}


# Other colours for walls and cloth, for `look = { texture = "textures/home/rose.webp" }`.
ROSE = ("#ffc0c4", "#ee8f9c", "#c55f7c")
SAGE = ("#cfe0a4", "#9fbe7c", "#6c9160")
SEA = ("#9fd6ee", "#5f9fd0", "#3a679f")
SAND = ("#fbe6bd", "#efc88e", "#cf9a62")
KINDS = {
    "home": {},
    "rose": kind(paper=("#fbe3df", "#f8d9d5", "#efc6c4"), panel=("#fbf5ee", "#f3ebe1", "#e0d3c6"), sofa=ROSE, cover=ROSE,
        cushion=("#fff1dd", "#f7dcb8", "#dcb287"), rug=("#d8749a", "#c0608a", "#8f4270"), carpet=("#dba7a2", "#cf9893", "#b67f7e"),
        curtain=("#fff2ea", "#f8ddd4", "#dfb3b0"), siding=("#fbd9d3", "#f1c2bd", "#d99c9c"), door=("#a25676", "#8a4366", "#642e50"),
        tile_dark=("#e0a3ae", "#d8949f", "#c57f8d")),
    "sage": kind(paper=("#eef0dc", "#e8ebd2", "#d9debd"), panel=("#8d6a52", "#7f5d48", "#6b4b3b"), sofa=SAGE, cover=SAGE, cushion=SAND,
        rug=("#6f9a72", "#5b8663", "#42664f"), carpet=("#90aa7f", "#849f74", "#718b64"), curtain=SAND, siding=("#a8bd94", "#93aa81", "#738a68"),
        door=("#d98a4a", "#bd6c38", "#8d4a2c"), tile_dark=("#8aa37c", "#7d9770", "#6b845f")),
    "sea": kind(paper=("#dcecf4", "#d2e5f0", "#bdd5e4"), panel=("#4f79a6", "#466f9c", "#375b86"), sofa=("#f5f1e8", "#dfd9cd", "#b1aba4"),
        cover=SEA, cushion=("#ffd873", "#fbb850", "#e58a3c"), rug=("#3f6ea6", "#345f96", "#27477a"), rug_light=("#f6fbff", "#dbe9f2", "#aec6d6"),
        carpet=("#6d93b8", "#6289af", "#51769c"), curtain=("#fbfdff", "#dfeaf2", "#aec3d3"), siding=("#8db7d4", "#76a3c5", "#5a83a8"),
        door=("#f3c34d", "#dfa53a", "#b3772b"), tile_dark=("#5f8fb8", "#5586b0", "#46749c")),
}

FURNITURE = RAW / "kaykit/dl/furniture-bits/x/KayKit_Furniture_Bits_1.0_FREE/Assets/gltf"
RESTAURANT = RAW / "kaykit/dl/restaurant-bits/x/KayKit_Restaurant_Bits_1.0_FREE/Assets/gltf"
F = {(0, 0): "wood", (1, 0): "wood", (2, 0): "wood", (3, 0): "wood-light", (4, 0): "wood-light", (5, 0): "birch", (6, 0): "metal",
    (7, 0): "white", (0, 1): "yellow", (1, 1): "yellow", (2, 1): "blue", (3, 1): "blue", (4, 1): "sheet", (5, 1): "sheet",
    (6, 1): "sheet", (7, 1): "pot", (0, 2): "metal", (1, 2): "shade", (2, 2): "black", (3, 2): "white", (4, 2): "birch",
    (5, 2): "wood", (6, 2): "leaf-light", (7, 2): "leaf"}
R = {(0, 0): "black", (1, 0): "black", (2, 0): "metal-dark", (3, 0): "metal", (4, 0): "enamel", (5, 0): "counter", (6, 0): "wood",
    (7, 0): "stone", (0, 1): "blue", (1, 1): "red", (2, 1): "mint", (3, 1): "flesh", (4, 1): "cream", (5, 1): "birch", (6, 1): "bread",
    (7, 1): "stone", (0, 2): "lettuce", (1, 2): "green", (2, 2): "cheese", (3, 2): "cheese", (4, 2): "carrot", (5, 2): "meat-raw",
    (6, 2): "meat", (7, 2): "tomato", (0, 3): "glass", (1, 3): "glass", (4, 3): "counter", (5, 3): "enamel", (6, 3): "counter",
    (7, 3): "enamel"}
SIZE = 0.75


def furniture(name, **names):
    return load(FURNITURE / f"{name}.gltf", Runs(8, 4, F)).named(names).moved(turn=180, scale=SIZE)


def small(name, scale=0.6, **more):
    """Dishes and food are as large as chairs in the pack."""
    return kitchen(name, **more).moved(scale=scale)


def kitchen(name, at=(0, 0, 0), only=None, drop=(), **names):
    thing = load(RESTAURANT / f"{name}.gltf", Runs(8, 4, R), only=only, drop=drop, origin=bool(only)).named(names)
    return Thing().add(thing, at, 0).moved(turn=180, scale=SIZE)


def together(*things):
    """Things with their places: (thing, at, turn, scale)."""
    all_of = Thing()
    for thing, at, *more in things:
        all_of.add(thing, at, *more)
    return all_of


# --- Walls ---------------------------------------------------------------------------------------------------------

HIGH, THICK = 3.0, 0.3
# The tops of walls are a little lower, below the floor of the next storey, and roofs lie below those.
TOP = HIGH - 0.01
E, N, W, S = (1, 0), (0, -1), (-1, 0), (0, 1)
INSIDE = [((0.03, 0), (0.03, 0.2), "trim"), ((0.03, 0.2), (0, 0.23), "trim"), ((0, 0.23), (0, 1.0), "panel"),
    ((0, 1.0), (0.035, 1.02), "trim"), ((0.035, 1.02), (0.035, 1.08), "trim"), ((0.035, 1.08), (0, 1.1), "trim"),
    ((0, 1.1), (0, 2.86), "paper"), ((0, 2.86), (0.05, 2.92), "trim"), ((0.05, 2.92), (0.05, HIGH), "trim")]
# All of it is before the trims of the inside, which it covers.
OUTSIDE = [((0.12, 0), (0.12, 0.3), "foundation"), ((0.12, 0.3), (0.05, 0.34), "foundation")]
OUTSIDE += [segment for i in range(10) for segment in (((0.09, 0.34 + 0.25 * i), (0.05, 0.575 + 0.25 * i), "siding"),
    ((0.05, 0.575 + 0.25 * i), (0.09, 0.59 + 0.25 * i), "groove"))][:-1]
OUTSIDE += [((0.05, 2.825), (0.1, 2.86), "trim"), ((0.1, 2.86), (0.1, HIGH), "trim")]


def cut_at(profile, heights):
    """The same profile with a step at each of these heights."""
    for high in heights:
        new = []
        for (p, a), (q, b), color in profile:
            if a < high < b:
                m = p + (q - p) * (high - a) / (b - a)
                new += [((p, a), (m, high), color), ((m, high), (q, b), color)]
            else:
                new.append(((p, a), (q, b), color))
        profile = new
    return profile


def side(shape, along, out, profile, spans):
    """One side of a wall. `spans(p, y)` gives from where to where it goes, for a face so far out and so high."""
    flip = along[0] * out[1] - along[1] * out[0] > 0
    for (p, a), (q, b), color in profile:
        for one, two in zip(spans(p, (a + b) / 2), spans(q, (a + b) / 2)):
            four = [(u, r, y) for u, r, y in ((one[0], p, a), (one[1], p, a), (two[1], q, b), (two[0], q, b))]
            points = [(along[0] * u + out[0] * (THICK / 2 + r), y, along[1] * u + out[1] * (THICK / 2 + r)) for u, r, y in four]
            shape.face(points if flip else points[::-1], color)


def walls(arms):
    """A wall with arms in these directions, 1.5 m long each."""
    shape, half = Shape(), THICK / 2
    for arm in arms:
        back = (-arm[0], -arm[1])
        for out in ((arm[1], -arm[0]), (-arm[1], arm[0])):
            def spans(p, _, out=out, back=back):
                start = half + p if out in arms else 0 if back in arms else -half - p
                return [(start, 1.5)]
            side(shape, arm, out, INSIDE, spans)
    # Ends, where a wall goes on in no direction.
    for back in (E, N, W, S):
        along = (-back[1], back[0])
        others = [arm for arm in arms if arm not in (back, along, (-along[0], -along[1]))]
        if back not in arms and (len(arms) == 1 and others or not arms):
            side(shape, along, back, INSIDE, lambda p, _: [(-half - p, half + p)])
    top = [(-half, -half, half, half)] + [(min(0, a * 1.5) - half * (a == 0) + half * (a > 0), min(0, b * 1.5) - half * (b == 0) + half * (b > 0),
        max(0, a * 1.5) + half * (a == 0) - half * (a < 0), max(0, b * 1.5) + half * (b == 0) - half * (b < 0)) for a, b in arms]
    for x, z, x2, z2 in top:
        flat(shape, x, z, x2, z2, TOP, "cut")
    # What stands out at the top.
    lip = half + 0.05
    for a, b in arms or [(0, 0)]:
        x, x2 = (min(0, a * 1.5) - lip * (a == 0), max(0, a * 1.5) + lip * (a == 0)) if arms else (-lip, lip)
        z, z2 = (min(0, b * 1.5) - lip * (b == 0), max(0, b * 1.5) + lip * (b == 0)) if arms else (-lip, lip)
        flat(shape, x, z, x2, z2, TOP - 0.002, "trim")
    return shape


def opening(wide, low, high, back=INSIDE, sill=False):
    """A straight wall with a hole: a door or a window. `back` is what its other side, +Z, is like."""
    shape, half, half_wall = Shape(), wide / 2, THICK / 2

    def spans(_, y):
        return [(-1.5, -half), (half, 1.5)] if low < y < high else [(-1.5, 1.5)]
    side(shape, E, N, cut_at(INSIDE, [low, high]), spans)
    side(shape, E, S, cut_at(back, [low, high]), spans)
    flat(shape, -1.5, -half_wall, 1.5, half_wall, TOP, "cut")
    deep = THICK + (0.14 if back is INSIDE else 0.22)
    middle = 0 if back is INSIDE else 0.04
    for x in (-1, 1):
        shape.box((0.13, high - low, deep), "trim", (x * half, (low + high) / 2, middle), 0.02)
    shape.box((wide + 0.3, 0.15, deep + 0.04), "trim", (0, high + 0.05, middle), 0.02)
    if sill:
        shape.box((wide + 0.34, 0.09, deep + 0.16), "trim", (0, low - 0.02, middle), 0.02)
    return shape


def window(back=OUTSIDE):
    shape = opening(1.5, 0.95, 2.3, back, sill=True)
    shape.box((0.06, 1.3, 0.07), "trim", (0, 1.62, 0.02), 0.01)
    shape.box((1.42, 0.06, 0.07), "trim", (0, 1.75, 0.02), 0.01)
    return shape


def curtains():
    """Two cloths on a rod, in front of a wall whose middle is at the origin."""
    shape = Shape()
    z = -0.15 - 0.13
    shape.tube([(-1.05, 2.5, z), (1.05, 2.5, z)], 0.025, "brass", 6)
    for x in (-1.07, 1.07):
        shape.box((0.08, 0.08, 0.08), "brass", (x, 2.5, z), 0.02)
    for way in (-1, 1):
        count, rows = 9, [(0.55, 0.40), (1.35, 0.25), (1.5, 0.23), (2.0, 0.42), (2.49, 0.46)]
        lines = []
        for y, wide in rows:
            lines.append([(way * (0.99 - wide * i / (count - 1)), y, z + (0.045 if i % 2 else -0.045) * (0.6 if y > 2.4 or 1.3 < y < 1.6 else 1))
                for i in range(count)])
        for below, above in zip(lines, lines[1:]):
            for i in range(count - 1):
                four = [below[i], below[i + 1], above[i + 1], above[i]]
                shape.face(four, "curtain"), shape.face(four[::-1], "curtain")
        shape.box((0.27, 0.07, 0.12), "brass", (way * (0.99 - 0.115), 1.43, z), 0.02)
    return shape


def leaf(color, has_window=False):
    """A door, 1.42 m wide. Its origin is at the hinge, and it reaches to the left."""
    shape = Shape()
    shape.box((1.4, 2.24, 0.07), color, (-0.7, 1.13, 0), 0.012)
    panels = [(-1.02, 0.58, 0.44, 0.8), (-0.38, 0.58, 0.44, 0.8), (-1.02, 1.66, 0.44, 0.9), (-0.38, 1.66, 0.44, 0.9)]
    for i, (x, y, w, h) in enumerate(panels):
        shape.box((w, h, 0.105), "glass" if has_window and i > 1 else color, (x, y, 0), 0.03)
    for z in (-1, 1):
        shape.box((0.07, 0.2, 0.02), "brass", (-1.3, 1.08, z * 0.042), 0.005)
        knob = Shape().lathe([(0.02, 0), (0.025, 0.03), (0.05, 0.05), (0.055, 0.075), (0.03, 0.1), (0, 0.105)], "brass", 8, 60)
        shape.add(knob, (-1.3, 1.08, z * 0.04), (z * 90, 0, 0))
    return shape


def stairs():
    """12 steps, 3 m high and 6 m long, to the front."""
    shape, wide = Shape(), 1.38
    for i in range(12):
        z, y = -0.5 * i, 0.25 * i
        shape.box((2 * wide - 0.08, 0.07, 0.56), "wood-light", (0, y + 0.215, z - 0.25), 0.012)
        shape.face([(-wide + 0.04, y, z), (wide - 0.04, y, z), (wide - 0.04, y + 0.2, z), (-wide + 0.04, y + 0.2, z)], "trim")
    for x in (-1, 1):
        for out in (1, -1):
            points = [(x * wide + out * 0.04, y, z) for y, z in ((0, 0.06), (0, -6), (3.02, -6), (3.02, -5.94), (0.3, 0.06))]
            shape.face(points if out > 0 else points[::-1], "trim")
        top = [(x * wide - 0.04, 0.3, 0.06), (x * wide + 0.04, 0.3, 0.06), (x * wide + 0.04, 3.02, -5.94), (x * wide - 0.04, 3.02, -5.94)]
        shape.face(top, "trim")
        front = [(x * wide - 0.04, 0, 0.06), (x * wide + 0.04, 0, 0.06), (x * wide + 0.04, 0.3, 0.06), (x * wide - 0.04, 0.3, 0.06)]
        shape.face(front, "trim")
    return shape


def rail():
    shape = Shape()
    shape.box((3, 0.07, 0.11), "wood", (0, 0.97, 0), 0.02)
    shape.box((3, 0.06, 0.07), "trim", (0, 0.1, 0), 0.01)
    for i in range(12):
        shape.box((0.05, 0.82, 0.05), "trim", (-1.375 + 0.25 * i, 0.53, 0))
    return shape


# --- Floors ----------------------------------------------------------------------------------------------------------


def flat(shape, x, z, x2, z2, y, color):
    shape.face([(x, y, z2), (x2, y, z2), (x2, y, z), (x, y, z)], color)


def planks(size, seed):
    """Boards along X. Those of a small piece fit those of a large one."""
    shape, dice, half = Shape(), random.Random(seed), size / 2
    flat(shape, -half, -half, half, half, -0.004, "gap")
    wide = 0.25
    for i in range(round(size / wide)):
        z = -half + wide * i
        x, last = -half, None
        ends = [half] if size < 2 else sorted([-half + 0.5 * dice.randint(1, 5), half])
        for end in ends:
            color = dice.choice([c for c in ("plank", "plank", "plank-b", "plank-c") if c != last])
            flat(shape, x + 0.006 * (x > -half), z + 0.006, end - 0.006 * (end < half), z + wide - 0.006, 0, color)
            x, last = end, color
    return shape


def tiles(size, one, light, dark, gap=0.0):
    shape, half, count = Shape(), size / 2, round(size / one)
    if gap:
        flat(shape, -half, -half, half, half, -0.004, "trim")
    for i in range(count):
        for k in range(count):
            flat(shape, -half + one * i + gap, -half + one * k + gap, -half + one * (i + 1) - gap, -half + one * (k + 1) - gap, 0,
                light if (i + k) % 2 == 0 else dark)
    return shape


def plain(size, color, down=False):
    shape, half = Shape(), size / 2
    four = [(-half, 0, half), (half, 0, half), (half, 0, -half), (-half, 0, -half)]
    return shape.face(four[::-1] if down else four, color)


def roof(size):
    """A ceiling below, and a flat roof above, so that the sun stays outside."""
    shape, half = Shape(), size / 2
    shape.face([(-half, -0.02, -half), (half, -0.02, -half), (half, -0.02, half), (-half, -0.02, half)], "plaster")
    flat(shape, -half, -half, half, half, -0.015, "roof")
    return shape


# --- Furniture that is drawn here -------------------------------------------------------------------------------------


def front(shape, points, z, color):
    """A flat piece that looks to -Z, from points of (x, y) as one sees them from there, with +x at the left."""
    turn = sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(points, points[1:] + points[:1]))
    shape.face([(x, y, z) for x, y in (points[::-1] if turn > 0 else points)], color)


def round_piece(x, y, r, sides=14, start=0.0, end=math.tau):
    count = sides if end - start > 6 else sides + 1
    return [(x + r * math.cos(start + (end - start) * i / sides), y + r * math.sin(start + (end - start) * i / sides)) for i in range(count)]


def painting(name, what):
    """A frame of the pack with something in it."""
    frame = furniture(name, white="canvas")
    (x, y, z), (x2, y2, z2) = frame.of(["canvas"]).bounds()
    shape, w, h = Shape(), x2 - x, y2 - y

    def on(points, color, near):
        front(shape, [(x + w * a, y + h * b) for a, b in points], z - 0.002 * near, color)
    if what == "hills":
        on([(0, 0), (1, 0), (1, 1), (0, 1)], "sky", 1)
        on(round_piece(0.7, 0.66, 0.1 * h / w * 1.4 if w > h else 0.12, 12), "yellow", 2) if w < h else front(shape,
            round_piece(x + w * 0.7, y + h * 0.68, 0.13 * h, 12), z - 0.004, "yellow")
        on([(0, 0), (1, 0), (1, 0.3), (0.8, 0.45), (0.55, 0.5), (0.3, 0.38), (0, 0.55)], "leaf", 3)
        on([(0, 0), (1, 0), (1, 0.16), (0.7, 0.2), (0.35, 0.3), (0, 0.22)], "green", 4)
    elif what == "boat":
        on([(0, 0.35), (1, 0.35), (1, 1), (0, 1)], "cream", 1)
        on([(0, 0), (1, 0), (1, 0.38), (0, 0.38)], "blue", 2)
        on([(0.3, 0.26), (0.66, 0.26), (0.76, 0.38), (0.2, 0.38)], "wood", 3)
        on([(0.44, 0.42), (0.72, 0.42), (0.44, 0.84)], "white", 3)
        on([(0.4, 0.42), (0.4, 0.74), (0.24, 0.42)], "red", 3)
    else:
        on([(0, 0), (1, 0), (1, 1), (0, 1)], "cream", 1)
        on([(0.47, 0.1), (0.53, 0.1), (0.53, 0.62), (0.47, 0.62)], "leaf", 2)
        on([(0.5, 0.22), (0.76, 0.36), (0.72, 0.48), (0.5, 0.34)], "leaf", 3)
        for i in range(6):
            a = math.tau * i / 6
            front(shape, round_piece(x + w * 0.5 + 0.17 * w * math.cos(a), y + h * 0.68 + 0.17 * w * math.sin(a), 0.12 * w, 8), z - 0.006, "red")
        front(shape, round_piece(x + w * 0.5, y + h * 0.68, 0.1 * w, 8), z - 0.008, "yellow")
    return frame.of(["canvas"], False).add(drawn(shape))


def row_of_books(shape, dice, x, x2, y, z, most):
    while x < x2 - 0.05:
        wide, high = dice.uniform(0.045, 0.085), dice.uniform(0.7, 0.95) * most
        if x + wide > x2:
            break
        if dice.random() < 0.12:
            x += dice.uniform(0.06, 0.2)
            continue
        color = dice.choice(["red", "blue", "yellow", "green", "cream", "door", "carrot"])
        shape.box((wide - 0.006, high, 0.24), color, (x + wide / 2, y + high / 2, z))
        x += wide


def bookcase():
    shape, dice = Shape(), random.Random(3)
    for x in (-0.76, 0.76):
        shape.box((0.08, 2.1, 0.42), "wood", (x, 1.05, -0.22), 0.012)
    shape.box((1.68, 0.1, 0.48), "wood", (0, 2.12, -0.23), 0.02)
    shape.box((1.46, 0.02, 0.0), "wood", (0, 0, 0))
    front(shape, [(-0.74, 0.05), (0.74, 0.05), (0.74, 2.08), (-0.74, 2.08)], -0.03, "wood-light")
    for i, y in enumerate((0.12, 0.62, 1.12, 1.62)):
        shape.box((1.46, 0.06, 0.38), "wood", (0, y, -0.21))
        row_of_books(shape, dice, -0.7 + 0.3 * (i == 2), 0.7 - 0.45 * (i == 1), y + 0.03, -0.22, 0.38)
    pot = Shape().lathe([(0.07, 0), (0.1, 0.14), (0, 0.14)], "pot", 8, 60)
    pot.lathe([(0.02, 0.12), (0.11, 0.2), (0.07, 0.3), (0, 0.33)], "leaf", 8, 60)
    shape.add(pot, (0.46, 0.65, -0.22)), shape.add(pot, (-0.55, 1.15, -0.22))
    return shape


def wardrobe():
    shape = Shape()
    shape.box((1.5, 2.0, 0.62), "wood", (0, 1.1, -0.32), 0.02)
    shape.box((1.62, 0.12, 0.7), "wood-light", (0, 2.14, -0.33), 0.03)
    for x in (-0.36, 0.36):
        shape.box((0.68, 1.8, 0.05), "wood-light", (x, 1.12, -0.645), 0.015)
        shape.box((0.46, 0.66, 0.05), "birch", (x, 1.55, -0.665), 0.02)
        shape.box((0.46, 0.66, 0.05), "birch", (x, 0.72, -0.665), 0.02)
        shape.box((0.05, 0.16, 0.05), "brass", (0.07 * (1 if x > 0 else -1), 1.13, -0.69), 0.015)
    for x in (-0.65, 0.65):
        for z in (-0.1, -0.55):
            shape.box((0.12, 0.12, 0.12), "wood", (x, 0.06, z), 0.02)
    return shape


def fireplace():
    shape = Shape()
    for x in (-0.72, 0.72):
        shape.box((0.42, 1.12, 0.62), "brick", (x, 0.56, -0.31), 0.03)
    shape.box((1.86, 0.3, 0.62), "brick", (0, 1.0, -0.31), 0.03)
    shape.box((2.1, 0.1, 0.76), "wood", (0, 1.2, -0.35), 0.025)
    shape.box((2.0, 0.08, 1.0), "stone", (0, 0.04, -0.5), 0.02)
    front(shape, [(-0.55, 0.05), (0.55, 0.05), (0.55, 0.9), (-0.55, 0.9)], -0.03, "black")
    for a, b in (((-0.34, 0.16, -0.24), (0.34, 0.16, -0.3)), ((-0.3, 0.17, -0.44), (0.3, 0.15, -0.36)), ((-0.24, 0.3, -0.3), (0.26, 0.28, -0.4))):
        shape.tube([a, b], 0.075, "wood", 7)
    for k, (y, x, z, w) in enumerate([(0.3, -0.72, -0.62, 0.2), (0.62, 0.66, -0.62, 0.2), (0.85, -0.66, -0.62, 0.18), (0.36, 0.8, -0.62, 0.16)]):
        shape.box((w, 0.1, 0.03), "stone", (x, y, z), 0.01)
    return shape


def tub():
    shape = Shape()

    def ring(x, z, cut, y):
        return [(-x + cut, y, z), (x - cut, y, z), (x, y, z - cut), (x, y, -z + cut), (x - cut, y, -z), (-x + cut, y, -z), (-x, y, -z + cut),
            (-x, y, z - cut)]
    rings = [ring(0.78, 0.36, 0.2, 0.09), ring(0.9, 0.44, 0.22, 0.4), ring(0.94, 0.47, 0.22, 0.62), ring(0.98, 0.51, 0.23, 0.63),
        ring(0.98, 0.51, 0.23, 0.69), ring(0.9, 0.43, 0.21, 0.69), ring(0.86, 0.4, 0.2, 0.52)]
    shape.rings(rings, "enamel", 60)
    shape.face(ring(0.865, 0.405, 0.2, 0.53), "water")
    for x in (-0.62, 0.62):
        for z in (-0.26, 0.26):
            shape.box((0.1, 0.12, 0.1), "brass", (x, 0.06, z), 0.03)
    shape.tube([(0.8, 0.66, 0), (0.8, 0.9, 0), (0.72, 0.96, 0), (0.6, 0.94, 0), (0.58, 0.86, 0)], 0.03, "metal", 6)
    for z in (-0.13, 0.13):
        shape.box((0.07, 0.07, 0.07), "metal", (0.82, 0.76, z), 0.02)
    return shape


def basin():
    shape = Shape()
    shape.add(Shape().lathe([(0.17, 0), (0.13, 0.08), (0.09, 0.3), (0.12, 0.6)], "enamel", 10, 60), (0, 0, -0.24))

    def ring(x, z, cut, y):
        return [(-x + cut, y, z), (x - cut, y, z), (x, y, z - cut), (x, y, -z + cut), (x - cut, y, -z), (-x + cut, y, -z), (-x, y, -z + cut),
            (-x, y, z - cut)]
    bowl = Shape().rings([ring(0.15, 0.13, 0.07, 0.58), ring(0.32, 0.23, 0.1, 0.7), ring(0.35, 0.26, 0.1, 0.82), ring(0.27, 0.18, 0.08, 0.82),
        ring(0.2, 0.12, 0.07, 0.7)], "enamel", 60)
    bowl.face(ring(0.2, 0.12, 0.07, 0.7), "metal")
    shape.add(bowl, (0, 0, -0.27))
    shape.tube([(0, 0.8, -0.05), (0, 0.98, -0.06), (0, 1.0, -0.16), (0, 0.94, -0.22)], 0.025, "metal", 6)
    for x in (-0.1, 0.1):
        shape.box((0.06, 0.06, 0.06), "metal", (x, 0.86, -0.06), 0.015)
    return shape


def mirror():
    shape = Shape()
    shape.box((0.72, 0.92, 0.05), "birch", (0, 0, -0.025), 0.02)
    front(shape, [(-0.3, -0.4), (0.3, -0.4), (0.3, 0.4), (-0.3, 0.4)], -0.052, "glass")
    front(shape, [(-0.2, -0.4), (-0.05, -0.4), (0.3, 0.2), (0.3, 0.4)], -0.054, "sky")
    return shape


def toilet():
    shape = Shape()

    def ring(r, z, y):
        return [(r * math.sin(a), y, z - r * 1.25 * math.cos(a)) for a in (math.tau * i / 12 for i in range(12))][::-1]
    shape.rings([ring(0.15, -0.34, 0), ring(0.13, -0.36, 0.1), ring(0.21, -0.4, 0.34), ring(0.24, -0.4, 0.4), ring(0.24, -0.4, 0.42)], "enamel", 60)
    shape.rings([ring(0.25, -0.4, 0.42), ring(0.26, -0.4, 0.45), ring(0.23, -0.4, 0.48)], "birch", 60)
    shape.face(ring(0.23, -0.4, 0.48)[::-1], "birch")
    shape.box((0.54, 0.42, 0.22), "enamel", (0, 0.62, -0.12), 0.04)
    shape.box((0.58, 0.06, 0.26), "enamel", (0, 0.86, -0.13), 0.02)
    shape.box((0.1, 0.03, 0.06), "metal", (0, 0.9, -0.13), 0.01)
    return shape


def pendant(shade):
    """Hangs from its origin."""
    shape = Shape()
    if shade:
        shape.lathe([(0.36, -0.95), (0.35, -0.9), (0.12, -0.64), (0.06, -0.62)], "shade", 12, 60)
        return shape.lathe([(0.06, -0.63), (0.11, -0.66), (0.33, -0.92), (0.36, -0.95)], "shade", 12, 60)
    shape.lathe([(0.0, -0.05), (0.09, -0.04), (0.09, 0)], "brass", 8, 60)
    return shape.tube([(0, 0, 0), (0, -0.63, 0)], 0.018, "black", 5)


def clock():
    shape = Shape()
    disc = Shape().lathe([(0.26, 0), (0.28, 0.02), (0.28, 0.06), (0.24, 0.08), (0.23, 0.06)], "wood", 16, 60)
    shape.add(disc, (0, 0, 0), (-90, 0, 0))
    front(shape, round_piece(0, 0, 0.235, 16), -0.061, "cream")
    for i in range(12):
        a = math.tau * i / 12
        r, s = 0.2, 0.012 if i % 3 else 0.02
        front(shape, round_piece(r * math.cos(a), r * math.sin(a), s, 4), -0.063, "black")
    front(shape, [(-0.012, -0.03), (0.012, -0.03), (0.008, 0.17), (-0.008, 0.17)], -0.065, "black")
    front(shape, [(-0.02, -0.02), (0.02, 0.02), (-0.08, 0.11), (-0.1, 0.09)], -0.066, "red")
    return shape


def television():
    shape = Shape()
    shape.box((1.35, 0.82, 0.1), "black", (0, 0.55, 0), 0.03)
    front(shape, [(-0.62, 0.2), (0.62, 0.2), (0.62, 0.9), (-0.62, 0.9)], -0.052, "metal-dark")
    front(shape, [(-0.62, 0.2), (-0.3, 0.2), (0.4, 0.9), (0.1, 0.9)], -0.054, "metal")
    shape.box((0.16, 0.12, 0.08), "black", (0, 0.1, 0.02))
    shape.box((0.7, 0.05, 0.3), "black", (0, 0.025, 0), 0.015)
    return shape


def plant():
    """A tall one with large leaves."""
    shape, dice = Shape(), random.Random(8)
    shape.lathe([(0.17, 0), (0.25, 0.36), (0.28, 0.36), (0.28, 0.44), (0.23, 0.44), (0.22, 0.38), (0, 0.39)], "pot", 12, 60)
    for i in range(11):
        turn, long, up = math.tau * i * 0.382 + dice.uniform(-0.2, 0.2), dice.uniform(0.5, 0.75), dice.uniform(0.55, 1.35)
        way, across = (math.sin(turn), math.cos(turn)), (math.cos(turn), -math.sin(turn))
        root = (0.03 * way[0], 0.38, 0.03 * way[1])
        joint = (way[0] * 0.12, 0.38 + up * 0.75, way[1] * 0.12)
        shape.tube([root, joint], 0.014, "leaf", 4)
        line = [(0, 0, 0.02), (0.3, 0.16, 0.17), (0.65, 0.16, 0.2), (0.92, 0.0, 0.1), (1.0, -0.06, 0.0)]
        rows = []
        for t, high, wide in line:
            mid = (joint[0] + way[0] * long * t, joint[1] + high * 1.1, joint[2] + way[1] * long * t)
            rows.append([(mid[0] + across[0] * wide * k, mid[1] - 0.05 * abs(k) * (wide > 0.05), mid[2] + across[1] * wide * k) for k in (-1, 0, 1)])
        color = "leaf" if i % 3 else "green"
        for one, two in zip(rows, rows[1:]):
            for k in range(2):
                four = [one[k], one[k + 1], two[k + 1], two[k]]
                shape.face(four, color, 60), shape.face(four[::-1], color, 60)
    return shape


def crate(name):
    return kitchen(f"crate_{name}" if name else "crate").moved(scale=0.6)


THINGS = {
    "wall": lambda: drawn(walls([E, W]), 0, HIGH), "wall-corner": lambda: drawn(walls([E, N]), 0, HIGH),
    "wall-t": lambda: drawn(walls([E, W, N]), 0, HIGH), "wall-cross": lambda: drawn(walls([E, W, N, S]), 0, HIGH),
    "wall-end": lambda: drawn(walls([E]), 0, HIGH), "post": lambda: drawn(walls([]), 0, HIGH),
    "skin": lambda: drawn(skin(), 0, HIGH),
    "doorway": lambda: drawn(opening(1.44, 0, 2.3), 0, HIGH), "doorway-front": lambda: drawn(opening(1.44, 0, 2.3, OUTSIDE), 0, HIGH),
    "archway": lambda: drawn(opening(2.3, 0, 2.5), 0, HIGH), "window": lambda: drawn(window(), 0, HIGH),
    "curtains": lambda: drawn(curtains()), "door": lambda: drawn(leaf("trim")), "door-front": lambda: drawn(leaf("door", True)),
    "stairs": lambda: drawn(stairs()), "rail": lambda: drawn(rail()),
    "rail-post": lambda: drawn(Shape().box((0.14, 1.08, 0.14), "wood", (0, 0.54, 0), 0.02).box((0.2, 0.06, 0.2), "wood-light", (0, 1.1, 0), 0.02)),
    "floor-planks": lambda: drawn(planks(3, 1)), "floor-planks-b": lambda: drawn(planks(3, 2)), "floor-planks-small": lambda: drawn(planks(1.5, 5)),
    "floor-tiles": lambda: drawn(tiles(3, 0.75, "tile", "tile-dark")), "floor-tiles-small": lambda: drawn(tiles(1.5, 0.75, "tile", "tile-dark")),
    "floor-bath": lambda: drawn(tiles(3, 0.375, "bath-tile", "bath-tile", 0.012)),
    "floor-bath-small": lambda: drawn(tiles(1.5, 0.375, "bath-tile", "bath-tile", 0.012)),
    "floor-carpet": lambda: drawn(plain(3, "carpet")), "floor-carpet-small": lambda: drawn(plain(1.5, "carpet")),
    "ceiling": lambda: drawn(roof(3)),
    # To sit and to lie.
    "sofa": lambda: furniture("couch_pillows", yellow="cushion", blue="sofa"), "armchair": lambda: furniture("armchair_pillows", yellow="sofa", blue="cushion"),
    "chair": lambda: furniture("chair_A", blue="cushion"), "chair-wood": lambda: furniture("chair_B_wood"),
    "stool": lambda: furniture("chair_stool", blue="cushion"), "stool-round": lambda: kitchen("chair_stool"),
    "bed": lambda: furniture("bed_single_B", blue="cover"), "bed-double": lambda: furniture("bed_double_B", blue="cover"),
    "pillow": lambda: furniture("pillow_A", yellow="cushion").grounded(),
    # Tables and cupboards.
    "table": lambda: furniture("table_medium"), "table-long": lambda: furniture("table_medium_long"), "table-low": lambda: furniture("table_low"),
    "table-small": lambda: furniture("table_small"), "table-round": lambda: kitchen("table_round_A", counter="wood-light"),
    "cabinet": lambda: furniture("cabinet_medium"), "cabinet-small": lambda: furniture("cabinet_small"),
    "shelf": lambda: furniture("shelf_B_large_decorated"), "shelf-small": lambda: furniture("shelf_B_small_decorated"),
    "bookcase": lambda: drawn(bookcase()), "wardrobe": lambda: drawn(wardrobe()),
    # Light and what makes it cosy.
    "lamp": lambda: furniture("lamp_standing").of(["shade"], False), "lamp-shade": lambda: furniture("lamp_standing").of(["shade"]),
    "lamp-small": lambda: furniture("lamp_table").of(["shade"], False), "lamp-small-shade": lambda: furniture("lamp_table").of(["shade"]),
    "pendant": lambda: drawn(pendant(False)), "pendant-shade": lambda: drawn(pendant(True)), "fireplace": lambda: drawn(fireplace()),
    "rug": lambda: furniture("rug_rectangle_stripes_A", yellow="rug"), "rug-oval": lambda: furniture("rug_oval_A", yellow="rug-light"),
    "mat": lambda: drawn(Shape().box((1.1, 0.03, 0.62), "rug", (0, 0.015, 0), 0.01).box((0.9, 0.032, 0.42), "rug-light", (0, 0.017, 0), 0.01)),
    "picture": lambda: painting("pictureframe_large_B", "hills"), "picture-high": lambda: painting("pictureframe_medium", "flower"),
    "picture-small": lambda: painting("pictureframe_small_A", "boat"), "photo": lambda: painting("pictureframe_standing_A", "flower"),
    "clock": lambda: drawn(clock()), "television": lambda: drawn(television()), "mirror": lambda: drawn(mirror()),
    "plant": lambda: drawn(plant()), "cactus": lambda: furniture("cactus_medium_A"), "cactus-small": lambda: furniture("cactus_small_A"),
    "books": lambda: furniture("book_set").grounded(), "book": lambda: furniture("book_single").grounded(),
    # Of the bath.
    "tub": lambda: drawn(tub()), "basin": lambda: drawn(basin()), "toilet": lambda: drawn(toilet()),
    # Of the kitchen.
    "counter": lambda: kitchen("kitchencounter_straight_B"), "counter-corner": lambda: kitchen("kitchencounter_innercorner"),
    "sink": lambda: kitchen("kitchencounter_sink"), "stove": lambda: kitchen("stove_multi"), "hood": lambda: kitchen("extractorhood").moved((0, -0.06, 0)),
    "oven": lambda: kitchen("oven", drop=("oven_door",)), "oven-door": lambda: kitchen("oven", only="oven_door"),
    "fridge": lambda: kitchen("fridge_B", drop=("fridge_B_door",)), "fridge-door": lambda: kitchen("fridge_B", only="fridge_B_door"),
    "cupboard": lambda: kitchen("kitchencabinet").moved((0, -0.06, 0)), "towels": lambda: kitchen("shelf_papertowel"),
    # Small things for tables and hands.
    "plate": lambda: small("plate"), "bowl": lambda: small("bowl"), "pot": lambda: small("pot_A_stew", 0.7), "pan": lambda: small("pan_A", 0.7),
    "board": lambda: together((small("cuttingboard"), (0, 0, 0)), (small("knife"), (0.16, 0.08, 0.12), 80, 1, 90)),
    "dishes": lambda: small("dishrack_plates", 0.75),
    "jars": lambda: together((small("jar_A_large", 0.7), (-0.2, 0, 0.02)), (small("jar_B_medium", 0.7), (0.05, 0, -0.03)),
        (small("jar_D_small", 0.7), (0.3, 0, 0.03))),
    "sauces": lambda: together((small("ketchup"), (-0.08, 0, 0)), (small("mustard"), (0.08, 0, 0.03))),
    "burger": lambda: small("food_burger"), "stew": lambda: small("food_stew"), "dinner": lambda: small("food_dinner"),
    "cheese": lambda: small("food_ingredient_cheese", 0.5).grounded(), "bun": lambda: small("food_ingredient_bun", 0.5).grounded(),
    "carrot": lambda: small("food_ingredient_carrot", 0.5).grounded(), "tomato": lambda: small("food_ingredient_tomato", 0.5).grounded(),
    "crate": lambda: crate(""), "crate-tomatoes": lambda: crate("tomatoes"), "crate-carrots": lambda: crate("carrots"),
    "crate-buns": lambda: crate("buns"),
}


def skin():
    """The outside of half a cell of wall. It ends at a slant, so that two of them meet at a corner."""
    shape = Shape()
    side(shape, E, N, OUTSIDE, lambda p, _: [(-0.9 - p, 0.9 + p)])
    y, out = TOP - 0.001, 0.07
    shape.face([(-0.9, y, -0.14), (0.9, y, -0.14), (0.9 + out, y, -0.15 - out), (-0.9 - out, y, -0.15 - out)], "trim")
    return shape


# --- Prefabs ---------------------------------------------------------------------------------------------------------


def number(value):
    return f"{round(value, 2) + 0:g}"


def box(size, offset):
    return f"shape.box.size = [{', '.join(map(number, size))}], offset = [{', '.join(map(number, offset))}]"


def around(bounds, high=None, thin=0.0):
    """A box as large as a model, or only up to a height."""
    (x, y, z), (x2, y2, z2) = bounds
    y, y2 = max(y, 0) if y < 0.05 else y, y2 if high is None else high
    return box((x2 - x - thin, y2 - y, z2 - z - thin), ((x + x2) / 2, (y + y2) / 2, (z + z2) / 2))


def boxes(*parts):
    if len(parts) == 1:
        return f"collider = {{ {box(*parts[0])} }}"
    lines = "\n".join(f"    {{ {box(size, at)} }}," for size, at in parts)
    return f"[collider.shape.compound]\nparts = [\n{lines}\n]"


GLOW = 'color = "#fbe6c2", emission = "#ffcf8c"'
HAND = 'opens = {{ by = "hand", turn = [{}], reach = 1.7, sounds = ["{}-open", "{}-close"] }}'


def lamp(at, energy, reach):
    """What a lamp has beside its foot. The two parts go out together."""
    return "\n".join(["switch = {}", "[parts.shade]", 'mesh.model.file = "models/home/NAME-shade.glb"', f"material = {{ {GLOW}, energy = 0.3 }}",
        "[parts.light]", f"at = [0, {at}, 0]", f'light = {{ color = "#ffc98c", energy = {energy}, range = {reach} }}'])


def chairs(*places):
    """Seats: where the feet of somebody stand who sits there, and where he looks, in degrees to the left."""
    listed = ", ".join(f"[{number(x)}, 0, {number(z)}]" for x, z in places)
    return f"seat = {{ places = [{listed}] }}"


def parts(**all_of):
    """Other prefabs in their places: name = (prefab, at, turn)."""
    lines = ["[parts]"]
    for name, (prefab, at, *turn) in all_of.items():
        turned = f", transform.rotation = [0, {turn[0]}, 0]" if turn else ""
        lines.append(f'{name.replace("_", "-")} = {{ prefab = "home/{prefab}", at = [{", ".join(map(number, at))}]{turned} }}')
    return "\n".join(lines)


ALL, NONE = "all", None
# name: (what it is, its surface, its collider, more lines). `ALL` is a box around the model.
PREFABS = {
    "sofa": ("A sofa for two.", "carpet", boxes(((2.2, 0.42, 1.1), (0, 0.21, -0.05)), ((2.2, 0.9, 0.35), (0, 0.45, 0.36)), ((0.3, 0.6, 1.1),
        (0.97, 0.3, -0.05)), ((0.3, 0.6, 1.1), (-0.97, 0.3, -0.05))), chairs((-0.42, -0.62), (0.42, -0.62))),
    "armchair": ("An armchair.", "carpet", boxes(((1.3, 0.42, 1.1), (0, 0.21, -0.05)), ((1.3, 0.9, 0.35), (0, 0.45, 0.36)), ((0.3, 0.6, 1.1),
        (0.52, 0.3, -0.05)), ((0.3, 0.6, 1.1), (-0.52, 0.3, -0.05))), chairs((0, -0.62))),
    **{name: (about, "wood", boxes(((0.52, 0.38, 0.54), (0, 0.19, -0.01)), ((0.52, 0.94, 0.12), (0, 0.47, 0.27))), chairs((0, -0.36)))
        for name, about in (("chair", "A chair with a cushion."), ("chair-wood", "A chair of wood."))},
    "stool": ("A stool with a cushion.", "wood", ALL, chairs((0, -0.36))),
    "stool-round": ("A round stool.", "wood", ALL, chairs((0, -0.36))),
    "bed": ("A bed for one. Its head is at the back, +Z.", "carpet", boxes(((1.2, 0.42, 2.2), (0, 0.21, 0)), ((1.2, 0.75, 0.12), (0, 0.37, 1.06))),
        "seat = { lies = true, places = [[0, 0.46, -0.5]] }"),
    "bed-double": ("A bed for two. Its head is at the back, +Z.", "carpet", boxes(((2.3, 0.42, 2.2), (0, 0.21, 0)), ((2.3, 0.75, 0.12),
        (0, 0.37, 1.06))), "seat = { lies = true, places = [[0.53, 0.46, -0.5], [-0.53, 0.46, -0.5]] }"),
    "pillow": ("A pillow.", "carpet", ALL, "body = { mass = 0.5 }"),
    "table": ("A table, 1.5 metres wide.", "wood", ALL, ""), "table-long": ("A table, 2.3 metres long.", "wood", ALL, ""),
    "table-low": ("A low table for a living room.", "wood", ALL, ""), "table-small": ("A small table.", "wood", ALL, ""),
    "table-round": ("A round table, 2.3 metres wide.", "wood",
        "[collider]\nshape.cylinder = { radius = 1.1, height = 0.75 }\noffset = [0, 0.38, 0]", ""),
    "cabinet": ("A cupboard with drawers, 1.5 metres wide and 0.75 high.", "wood", ALL, ""),
    "cabinet-small": ("A small cupboard with drawers, for the side of a bed.", "wood", ALL, ""),
    "shelf": ("A shelf with books for a wall. Its back is at the origin, so hang it at a height of 1.6.", "wood", ALL, ""),
    "shelf-small": ("A small shelf with a plant for a wall. Its back is at the origin.", "wood", ALL, ""),
    "bookcase": ("A bookcase, 2.2 metres high. Its back is at the origin.", "wood", ALL, ""),
    "wardrobe": ("A wardrobe, 2.2 metres high. Its back is at the origin.", "wood", ALL, ""),
    "lamp": ("A lamp to stand on the floor, 1.9 metres high.", "metal", "collider = { shape.cylinder = { radius = 0.18, height = 1.85 }, "
        "offset = [0, 0.93, 0] }", lamp(1.55, 1.5, 7)),
    "lamp-small": ("A lamp for a table.", "metal", "collider = { shape.cylinder = { radius = 0.18, height = 0.7 }, offset = [0, 0.35, 0] }",
        lamp(0.5, 0.7, 5)),
    "pendant": ("A lamp for a ceiling. It hangs from its origin, so its height is 3 in a house of this set.", "", NONE, lamp(-0.95, 2, 8)),
    "fireplace": ("A fireplace with a fire. Its back is at the origin.", "stone", boxes(((0.42, 1.2, 0.62), (0.72, 0.6, -0.31)),
        ((0.42, 1.2, 0.62), (-0.72, 0.6, -0.31)), ((2.1, 0.4, 0.7), (0, 1.05, -0.35)), ((1.1, 0.4, 0.5), (0, 0.2, -0.3)), ((2, 0.08, 1), (0, 0.04, -0.5))),
        '[parts.fire]\nat = [0, 0.3, -0.34]\nemitter = { effect = "fire", scale = 0.4 }\nlight = { color = "#ff9a48", energy = 3, range = 8 }'),
    "rug": ("A rug, 2.3 by 1.5 metres.", "", NONE, ""), "rug-oval": ("A round rug, 2.3 by 1.5 metres.", "", NONE, ""),
    "mat": ("A mat for a door.", "", NONE, ""),
    "picture": ("A wide picture for a wall. Its back is at the origin, so hang it at a height of 1.7.", "", NONE, ""),
    "picture-high": ("A high picture for a wall. Its back is at the origin.", "", NONE, ""),
    "picture-small": ("A small picture for a wall. Its back is at the origin.", "", NONE, ""),
    "photo": ("A photo in a frame, for a table.", "", NONE, ""), "clock": ("A clock for a wall. Its back is at the origin.", "", NONE, ""),
    "television": ("A television for a cupboard.", "metal", ALL, ""), "mirror": ("A mirror for a wall. Its back is at the origin.", "", NONE, ""),
    "plant": ("A plant in a pot, 1.6 metres high.", "stone", "collider = { shape.cylinder = { radius = 0.27, height = 0.45 }, offset = [0, 0.22, 0] }", ""),
    "cactus": ("A cactus in a pot.", "stone", ALL, ""), "cactus-small": ("A small cactus in a pot.", "stone", ALL, "body = { mass = 1 }"),
    "books": ("A few books that stand.", "wood", ALL, ""), "book": ("A book.", "wood", ALL, "body = { mass = 0.6 }"),
    "tub": ("A bath with water.", "metal", ALL, ""), "toilet": ("A toilet. Its back is at the origin.", "stone", ALL, chairs((0, -0.78))),
    "basin": ("A basin for a bath. Its back is at the origin.", "stone", ALL, ""),
    "counter": ("A kitchen counter with drawers, 1.5 metres wide and deep.", "wood", ALL, ""),
    "counter-corner": ("A kitchen counter for a corner.", "wood", ALL, ""), "sink": ("A kitchen counter with a sink.", "metal",
        boxes(((1.5, 0.75, 1.5), (0, 0.375, 0))), ""), "stove": ("A stove with four burners.", "metal", boxes(((1.5, 0.84, 1.6), (0, 0.42, 0))), ""),
    "hood": ("A hood for the wall above a stove. Its origin is on the floor below it.", "metal", boxes(((1.5, 0.45, 1.2), (0, 1.72, -0.6)),
        ((0.8, 1, 0.8), (0, 2.45, -0.4))), ""),
    "oven": ("An oven whose door opens by hand.", "metal", boxes(((1.5, 1.5, 1.5), (0, 0.75, 0.1))),
        '[parts.door]\nat = [0.19, 0.32, -0.67]\nmesh.model.file = "models/home/oven-door.glb"\n' + HAND.format("-85, 0, 0", "chest", "chest")),
    "fridge": ("A fridge whose door opens by hand.", "metal", boxes(((1.5, 1.88, 1.1), (0, 0.94, 0.19))),
        '[parts.door]\nat = [-0.64, 0.94, -0.37]\nmesh.model.file = "models/home/fridge-door.glb"\nbody.kind = "kinematic"\n'
        'collider = { shape.box.size = [1.48, 1.86, 0.3], offset = [0.64, 0, -0.16] }\n' + HAND.format("0, 110, 0", "door", "door")),
    "cupboard": ("A white cupboard for the wall above a counter. Its origin is on the floor below it.", "wood", ALL, ""),
    "towels": ("A small shelf with paper towels, for a wall. Its back is at the origin.", "wood", NONE, ""),
    **{name: (about, "stone", ALL, f"body = {{ mass = {mass} }}") for name, about, mass in (("plate", "A plate.", 0.4), ("bowl", "A bowl.", 0.4),
        ("pan", "A pan.", 1), ("pot", "A pot with stew.", 2), ("jars", "Three jars.", 1), ("sauces", "Two bottles of sauce.", 0.5), ("cheese", "Cheese.", 0.4),
        ("bun", "A bun.", 0.2), ("carrot", "A carrot that stands on its tip.", 0.2), ("tomato", "A tomato.", 0.2), ("board", "A board with a knife.", 0.6),
        ("burger", "A burger on a plate.", 0.6), ("stew", "A bowl of stew.", 0.6), ("dinner", "A plate with meat and vegetables.", 0.6))},
    "dishes": ("Plates in a rack.", "stone", ALL, ""),
    **{name: (about, "wood", ALL, "") for name, about in (("crate", "An empty crate."), ("crate-tomatoes", "A crate of tomatoes."),
        ("crate-carrots", "A crate of carrots."), ("crate-buns", "A crate of buns."))},
}
FRAME = [((0.79, 3, 0.3), (1.1, 1.5, 0)), ((0.79, 3, 0.3), (-1.1, 1.5, 0)), ((1.5, 0.7, 0.3), (0, 2.65, 0))]
LEAF = """# Its origin is at the hinge.
[parts.leaf]
at = [0.7, 0, 0]
mesh.model.file = "models/home/{}.glb"
surface = "wood"
body.kind = "kinematic"
collider = {{ shape.box.size = [1.38, 2.24, 0.1], offset = [-0.7, 1.12, 0] }}
obstacle = {{ radius = 0, height = 0 }}   # Walkers plan their way through it: it opens for them. Remove this if it is locked.
opens = {{ by = "near", turn = [0, 100, 0], away = true, sounds = ["door-open", "door-close"] }}"""
WAY = """# {}
spawned = true
mesh.model.file = "models/home/{}.glb"
surface = "wood"
"""


def composed(back):
    """What fills a cell of a map, or a corner of a room: other prefabs in their places. `back` moves something to a wall."""
    at = lambda name, x=0.0: (x, 0, back(name))  # noqa: E731
    top = 0.75
    return {
        "bedside": ("A small cupboard with a lamp, for the side of a bed.", parts(cabinet=("cabinet-small", (0, 0, 0)),
            lamp=("lamp-small", (0, top, 0.05)))),
        "bed-set": ("A bed for two between two lamps. Its back is at the origin.", parts(bed=("bed-double", at("bed-double")),
            left=("bedside", at("cabinet-small", 1.6)), right=("bedside", at("cabinet-small", -1.6)))),
        "desk": ("A desk with a chair, a lamp and books. Its back is at the origin.", parts(table=("table-long", (0, 0, -0.8)),
            chair=("chair", (0.2, 0, -1.75), 180), lamp=("lamp-small", (-0.8, top, -0.4)), books=("books", (0.75, top, -0.35)))),
        "dining": ("A round table for four, with food.", parts(table=("table-round", (0, 0, 0)), one=("chair-wood", (0, 0, 1.35)),
            two=("chair-wood", (1.35, 0, 0), 90), three=("chair-wood", (0, 0, -1.35), 180), four=("chair-wood", (-1.35, 0, 0), 270),
            stew=("stew", (0, top, 0.62)), burger=("burger", (0.62, top, 0)), dinner=("dinner", (-0.62, top, 0)), sauces=("sauces", (0.05, top, 0.02)),
            plate=("plate", (0, top, -0.62)))),
        "table-set": ("A table for two, with plates.", parts(table=("table", (0, 0, 0)), one=("chair", (0, 0, 1.05)), two=("chair", (0, 0, -1.05), 180),
            plate=("dinner", (0, top, 0.4)), plate2=("stew", (0, top, -0.4)), cactus=("cactus-small", (0.52, top, 0)))),
        "sitting": ("A sofa and an armchair around a low table, on a rug. Its back is at the origin.", parts(rug=("rug-oval", (0, 0, -2.2)),
            sofa=("sofa", at("sofa")), table=("table-low", (0, 0.05, -2.55)), chair=("armchair", (2.2, 0, -2.45), 78), book=("book", (0.45, 0.43, -2.5)),
            cactus=("cactus-small", (-0.5, 0.43, -2.6)))),
        "television-set": ("A television on a cupboard. Its back is at the origin.", parts(cabinet=("cabinet", at("cabinet")),
            television=("television", (0, top, back("cabinet"))))),
        "kitchen-sink": ("A sink and a counter, 3 metres wide. Its back is at the origin.", parts(sink=("sink", at("sink", 0.75)),
            counter=("counter", at("counter", -0.75)), dishes=("dishes", (-1.05, top, -0.5)), jars=("jars", (-0.4, top, -0.3)))),
        "kitchen-stove": ("A stove with its hood, and a counter below a cupboard, 3 metres wide. Its back is at the origin.",
            parts(stove=("stove", at("stove", 0.75)), hood=("hood", (0.75, 0, 0)), counter=("counter", at("counter", -0.75)),
            cupboard=("cupboard", (-0.75, 0, 0)), pot=("pot", (1.05, 0.9, -1.05)), board=("board", (-0.75, top, -0.85)), carrot=("tomato", (-1.2, top, -0.6)))),
        "kitchen-fridge": ("A fridge and an oven, 3 metres wide. Its back is at the origin.", parts(fridge=("fridge", at("fridge", 0.75)),
            oven=("oven", at("oven", -0.75)))),
        "bath": ("A bath, a basin below a mirror and a toilet, 4.4 metres wide. Its back is at the origin.", parts(tub=("tub", at("tub", 1.2)),
            stand=("washstand", (-0.45, 0, 0)), toilet=("toilet", (-1.6, 0, 0)), mat=("mat", (-0.45, 0, -1.1)), towels=("towels", (1.2, 1.7, 0)))),
        "washstand": ("A basin below a mirror. Its back is at the origin.", parts(basin=("basin", (0, 0, 0)), mirror=("mirror", (0, 1.62, 0)))),
        "fireside": ("A fireplace below a picture. Its back is at the origin.", parts(fireplace=("fireplace", (0, 0, 0)),
            picture=("picture", (0, 1.95, 0)), photo=("photo", (0.7, 1.25, -0.3)), cactus=("cactus-small", (-0.7, 1.25, -0.3)))),
    }


def prefabs():
    """The text of each prefab, and how far a thing has to stand before a wall."""
    texts, backs = {}, {}
    for name, (about, surface, collider, more) in PREFABS.items():
        bounds = THINGS[name]().bounds()
        backs[name] = -bounds[1][2] - 0.04
        lines = [f"# {about}", "spawned = true", f'mesh.model.file = "models/home/{name}.glb"']
        lines += [f'surface = "{surface}"'] if surface and collider else []
        more = [line for line in more.replace("NAME", name).split("\n") if line]
        first = next((i for i, line in enumerate(more) if line.startswith("[")), len(more))
        collider = f"collider = {{ {around(bounds)} }}" if collider == ALL else collider or ""
        plain = [collider] if collider and not collider.startswith("[") else []
        tables = [collider] if collider.startswith("[") else []
        texts[name] = "\n".join(lines + plain + more[:first] + tables + more[first:]) + "\n"

    def back(name):
        return backs[name]
    for name, (about, text) in composed(back).items():
        texts[name] = f"# {about}\nspawned = true\n{text}\n"
    texts["doorway"] = WAY.format("A way through a wall, 1.4 metres wide.", "doorway") + boxes(*FRAME) + "\n"
    texts["archway"] = WAY.format("A wide way through a wall.", "archway") + boxes(((0.35, 3, 0.3), (1.32, 1.5, 0)), ((0.35, 3, 0.3), (-1.32, 1.5, 0)),
        ((2.3, 0.5, 0.3), (0, 2.75, 0))) + "\n"
    door = "A door that opens for everybody who comes near, away from them, and closes behind them. A locked one:\n" \
        '# parts.leaf = { remove = "obstacle", opens = { by = "hand", key = "red" } }'
    texts["door"] = WAY.format(door, "doorway") + boxes(*FRAME) + "\n" + LEAF.format("door") + "\n"
    texts["door-front"] = WAY.format("The door of the house. Its back, +Z, is outside. It opens for everybody who comes near.", "doorway-front") + \
        boxes(*FRAME) + "\n" + LEAF.format("door-front") + "\n"
    texts["window"] = WAY.format('A window. Its back, +Z, is outside. `remove = ["parts.curtains"]` takes the curtains away.', "window") + \
        '[parts.curtains]\nmesh.model.file = "models/home/curtains.glb"\n[parts.glass]\nat = [0, 1.62, 0.02]\nmesh.box.size = [1.44, 1.3, 0.02]\n' \
        'material = { color = "#a9d6e24d", finish = "tinted", roughness = 0.06, bend = 0.3, shadow = false }\n'
    texts["stairs"] = WAY.format("Stairs up to the next storey: 3 metres high, 6 long. They begin at the origin and rise to the front, -Z.", "stairs") + \
        "collider.shape.hull.points = [[-1.4, 0, 0.3], [-1.4, 3, -6], [-1.4, 0, -6], [1.4, 0, 0.3], [1.4, 3, -6], [1.4, 0, -6]]\n"
    texts["rail"] = WAY.format("A rail along the edge of a floor, 3 metres wide.", "rail") + "collider = { " + box((3, 1.05, 0.12), (0, 0.52, 0)) + " }\n"
    return texts, backs


if __name__ == "__main__":
    texts, backs = prefabs()
    for name, text in texts.items():
        (PIECE / f"assets/prefabs/home/{name}.toml").write_text(text)
    print({name: round(back, 2) for name, back in backs.items()})
    pack.ship(PIECE, "home", THINGS, Palette(COLORS), KINDS, WANTED)
