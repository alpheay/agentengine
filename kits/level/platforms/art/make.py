"""Makes the models, pictures and prefabs of `level/platforms`. See `level/nature/art/pack.py` for what it needs.

    python3 make.py RAW [NAME ..]     RAW holds the folders of the packs as they were downloaded

The ground of islands is drawn here: quarters of a cell with their edges, which `island` lays together. Things to jump on
and to collect come from two packs, with the colours of the palette below.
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
    "turf": ("#a9d352", "#7dba44", "#4a9438"),
    "turf-edge": ("#86c247", "#559e3c", "#347a3b"),
    "tuft": ("#c6e65f", "#7cbf42", "#418c39"),
    "earth": ("#c98a5b", "#a8694a", "#7a4a42"),
    "earth-dark": ("#8a5648", "#6b4240", "#4b3038"),
    "stone": ("#c9c2bb", "#978f91", "#686370"),
    "petal": ("#ffffff", "#ffe9ee", "#f2b9cc"),
    "gold": ("#ffe685", "#fdbf3f", "#d9862c"),
    "gold-dark": ("#eaa43a", "#c9782b", "#96502a"),
    "steel": ("#e4eaee", "#a9b5be", "#6d7985"),
    "steel-dark": ("#97a4af", "#6b7783", "#444e5a"),
    "black": ("#5d6472", "#343a47", "#1f232d"),
    "white": ("#ffffff", "#f1f4f6", "#c9d3da"),
    "wood": ("#d9a069", "#b1744a", "#7d4c36"),
    "wood-dark": ("#ab7049", "#85523a", "#5e3930"),
    "blue": ("#6cc7f5", "#3a9fe0", "#2b74bd"),
    "blue-dark": ("#3a86cf", "#2c5fae", "#27407f"),
    "red": ("#ff8a72", "#ec5145", "#bd3041"),
    "red-dark": ("#d13f43", "#a92b40", "#77203a"),
    "yellow": ("#ffe46f", "#fdc23a", "#ec952c"),
    "yellow-dark": ("#ee9f2f", "#d27c29", "#a45627"),
    "green": ("#9be36a", "#55bf52", "#2f9150"),
    "green-dark": ("#3da150", "#2b7f4c", "#205d46"),
    "pink": ("#ffb3cf", "#f471a8", "#c04a8d"),
    "cloud": ("#ffffff", "#f4f8fc", "#c6d8ea"),
}
KINDS = {
    "grass": {},
    "sand": {
        "turf": ("#fbe3a1", "#f1cb7c", "#d9a55a"), "turf-edge": ("#f3cf82", "#e2ad60", "#bf8347"),
        "tuft": ("#b5d07a", "#7ea455", "#55793f"), "earth": ("#dd9f68", "#c17e50", "#93583f"),
        "earth-dark": ("#a96a48", "#86503d", "#613a34"), "stone": ("#e3c8a5", "#b99579", "#876a5f"),
        "petal": ("#fff0f5", "#ff8fb0", "#d3527f"),
    },
    "snow": {
        "turf": ("#ffffff", "#f3f8fd", "#cfe0f0"), "turf-edge": ("#ffffff", "#dcebf7", "#a5c3dd"),
        "tuft": ("#eef7fb", "#b9d3de", "#7fa3b5"), "earth": ("#a9b6cb", "#7d8bab", "#565f86"),
        "earth-dark": ("#6b7598", "#4f5779", "#393e5b"), "stone": ("#dfe8f2", "#a3b3ca", "#6c7a98"),
        "petal": ("#ffffff", "#cfe4ff", "#8fb4e8"),
    },
    "candy": {
        "turf": ("#ffd9ea", "#ffa9cf", "#ee78ae"), "turf-edge": ("#ffc0dc", "#f98dbd", "#d95f9c"),
        "tuft": ("#d8fff0", "#8fe8cb", "#4fbfa2"), "earth": ("#f3c79a", "#d79a6d", "#a86c50"),
        "earth-dark": ("#8d5746", "#6c4039", "#4c2c2d"), "stone": ("#fff3dc", "#f0d2ad", "#c79c80"),
        "petal": ("#fff7c9", "#ffe27a", "#f0b13f"),
    },
}

kay = next(RAW.glob("kaykit/dl/kaykit-platformer/x/*/Assets/gltf"))
quat = RAW / "worlds/dl/q-platformer"


def kaykit(name, scale=0.75, main="blue", folder="blue"):
    """A thing of the KayKit pack. What is blue there gets the colour `main`."""
    cells = {(0, 6): main, (0, 7): f"{main}-dark", (2, 0): "steel", (2, 1): "steel-dark", (1, 0): "white", (1, 1): "white",
        (3, 0): "black", (3, 1): "black", (4, 0): "black", (4, 1): "black", (2, 2): "gold", (2, 3): "gold-dark",
        (5, 0): "wood", (5, 1): "wood-dark", (7, 0): "wood", (7, 1): "wood", (0, 2): "red", (0, 3): "red-dark",
        (2, 6): "gold", (2, 7): "gold-dark"}
    end = f"_{folder}" if folder != "neutral" else ""
    return load(kay / folder / f"{name}{end}.gltf", Runs(8, 8, cells)).moved(scale=scale)


FLAT = {"Metal": "steel", "DarkMetal": "steel-dark", "Black": "black", "Red": "red", "Red_Dark": "red-dark", "Grey": "steel",
    "White": "white", "Gold": "gold", "Gold_Dark": "gold-dark", "Wood": "wood", "Wood_Light": "wood", "Flag": "red",
    "Cloud": "cloud", "Main_Dark": "red", "Gem_Blue": "blue", "Gem_Green": "green", "Gem_Pink": "pink", "Tower": "stone",
    "Tower_Dark": "earth-dark", "Blue": "yellow", "Blue_Dark": "yellow-dark", "Pipe": "green-dark", "Pipe_Light": "green"}


def quaternius(name, scale, **names):
    """A thing of the Quaternius pack, whose plain colours become runs that are lighter at the top."""
    file = next(quat.glob(f"*/glTF/{name}.gltf"))
    return load(file, {**FLAT, **names}).moved(scale=scale).lit()


# --- The ground of islands -----------------------------------------------------------------------------------------
#
# A quarter is 1 x 1 metre, its cell has its middle at the origin, and what is open is to the right (+X) or to the front
# (+Z). A cap is one step high, from its turf at y = 0 down to -1. `wall` is the same below a cap.

ROUND = 0.42    # Of an outer corner.
IN = 0.05       # How far earth lies behind the edge of a cell.


def edge(way):
    """Points along an open side, with the direction to the outside."""
    if way == "edge":
        return [((1, 0, z), (1, 0, 0)) for z in (0, 0.25, 0.5, 0.75, 1)]
    points = [((1, 0, z), (1, 0, 0)) for z in (0, 0.29, 1 - ROUND)]
    for k in range(1, 4):
        a = math.pi / 2 * k / 4
        way = (math.cos(a), 0, math.sin(a))
        points.append(((1 - ROUND + ROUND * way[0], 0, 1 - ROUND + ROUND * way[2]), way))
    return points + [((x, 0, 1), (0, 0, 1)) for x in (1 - ROUND, 0.29, 0)]


def sweep(line, outline):
    """Rings of points, one for each point of an outline of (how far out, height), along a line."""
    return [[(p[0] + n[0] * (d - 1), y(i) if callable(y) else y, p[2] + n[2] * (d - 1)) for i, (p, n) in enumerate(line)]
        for d, y in outline]


def skin(rings, colors, soft):
    """Rings go down, and their points around to the right as seen from the outside."""
    return Shape().rings([ring[::-1] for ring in rings[::-1]], colors[::-1], soft, around=False)


def drops(count):
    """How deep the turf hangs at each point: the same at both ends, so that quarters fit."""
    deep = {5: (0.26, 0.4, 0.27, 0.35, 0.26), 9: (0.26, 0.38, 0.25, 0.36, 0.43, 0.3, 0.25, 0.4, 0.26)}[count]
    return lambda i: -deep[i]


def top(line=None):
    """The flat turf inside of an edge."""
    if line is None:
        return Shape().face([(0, 0, 0), (0, 0, 1), (1, 0, 1), (1, 0, 0)], "turf")
    inner = sweep(line, [(0.86, 0)])[0]
    ends = [(0, 0, 0)] if len(line) > 5 else [(0, 0, 1), (0, 0, 0)]
    shape = Shape()
    if len(line) > 5:
        for a, b in zip(inner, inner[1:]):
            shape.face([(0, 0, 0), b, a], "turf")
        return shape
    return shape.face([(0, 0, 0), (0, 0, 1), inner[-1], inner[0]], "turf") if ends else shape


def earth(line, high, low, seed):
    """Earth in layers, a little uneven, from one height to another."""
    rng = random.Random(seed)
    count = len(line)
    steps = [high, high - 0.4 * (high - low), high - 0.72 * (high - low), low]
    rings = []
    for k, y in enumerate(steps):
        uneven = [0 if i in (0, count - 1) or k in (0, 3) else rng.uniform(-0.045, 0.03) for i in range(count)]
        rings.append([(p[0] + n[0] * (u - IN), y + (0 if k in (0, 3) or i in (0, count - 1) else rng.uniform(-0.05, 0.05)),
            p[2] + n[2] * (u - IN)) for i, ((p, n), u) in enumerate(zip(line, uneven))])
    return skin(rings, ["earth", "earth-dark", "earth"], 0)


def shade(thing, low, high, of=("earth", "earth-dark", "stone")):
    """Earth is darker the deeper it lies."""
    thing.corners = [(p, n, c, low + (high - low) * (1 + p[1]) if c in of else light) for p, n, c, light in thing.corners]
    return thing


def turf_light(thing):
    thing.corners = [(p, n, c, 0.62 if c == "turf" else max(0.0, 1 + p[1] / 0.45) if c == "turf-edge" else light)
        for p, n, c, light in thing.corners]
    return thing


def pebble(at, size, seed):
    rng = random.Random(seed)
    stone = Shape().lathe([(0, -0.5), (0.75, -0.25), (1, 0.1), (0.6, 0.5), (0, 0.62)], "stone", 6, 0,
        bend=lambda p: tuple(v * size * rng.uniform(0.9, 1.1) for v in p))
    return drawn(stone).moved(at, rng.uniform(0, 360))


def cap(kind, seed=1):
    thing = Thing()
    if kind == "inner":
        # Where two sides meet in a corner that goes inwards, only this small one is open.
        rings = [[(1 - r * math.sin(a), y, 1 - r * math.cos(a)) for a in (0, math.pi / 4, math.pi / 2)]
            for r, y in ((0.14, 0), (0.02, -0.03))] + [[(1.0, -0.06, 1.0)] * 3]
        shape = Shape()
        for a, b in zip(rings[0], rings[0][1:]):
            shape.face([(0, 0, 0), b, a], "turf")
        shape.face([(0, 0, 0), (0, 0, 1), rings[0][-1]], "turf").face([(0, 0, 0), rings[0][0], (1, 0, 0)], "turf")
        for high, low in zip(rings, rings[1:]):
            for i in (0, 1):
                shape.face([high[i], high[i + 1], low[i + 1], low[i]], "turf-edge", 60)
        thing.add(turf_light(drawn(shape)))
        return thing.add(wall("inner", high=-0.05))
    line = edge(kind)
    hang = drops(len(line))
    rings = sweep(line, [(0.86, 0), (0.97, -0.03), (1.04, -0.11), (1.05, hang), (0.94, lambda i: hang(i) + 0.03)])
    thing.add(turf_light(drawn(skin(rings, ["turf", "turf-edge", "turf-edge", "turf-edge"], 60).add(top(line)))))
    return thing.add(shade(drawn(earth(line, -0.2, -1, seed)), 0.45, 1.0))


def wall(kind, seed=2, high=0.0, stones=()):
    if kind == "inner":
        k = 1 - IN
        shape = Shape().face([(1, high, k), (k, high, k), (k, -1, k), (1, -1, k)], "earth").face(
            [(k, high, k), (k, high, 1), (k, -1, 1), (k, -1, k)], "earth")
        thing = drawn(shape)
    else:
        thing = drawn(earth(edge(kind), high, -1, seed))
        for i, (at, size) in enumerate(stones):
            thing.add(pebble(at, size, seed + i))
    return shade(thing, 0.1, 0.45) if high == 0 else shade(thing, 0.45, 1.0)


def ramp(side):
    """Half of a cell that rises by one step to the front, -Z. `right` is open to the right, `mid` to neither side."""
    zs = [1 - 0.25 * k for k in range(9)]

    def y(z):
        return (1 - z) / 2

    if side == "mid":
        return turf_light(drawn(Shape().face([(0, 0, 1), (1, 0, 1), (1, 1, -1), (0, 1, -1)], "turf")))
    deep = (0.26, 0.4, 0.27, 0.35, 0.26, 0.4, 0.27, 0.35, 0.26)
    outline = [(0.86, lambda i: 0), (0.97, lambda i: -0.03), (1.04, lambda i: -0.11), (1.05, lambda i: -deep[i]),
        (0.94, lambda i: 0.03 - deep[i])]
    rings = [[(d, y(z) + down(i), z) for i, z in enumerate(zs)] for d, down in outline]
    shape = skin([ring[::-1] for ring in rings], ["turf", "turf-edge", "turf-edge", "turf-edge"], 60)
    shape.face([(0, 0, 1), (0.86, 0, 1), (0.86, 1, -1), (0, 1, -1)], "turf")
    thing = drawn(shape)
    thing.corners = [(p, n, c, 0.62 if c == "turf" else max(0.0, 1 + (p[1] - y(p[2])) / 0.45)) for p, n, c, _ in thing.corners]
    side_wall = drawn(Shape().face([(1 - IN, -0.02, 1), (1 - IN, -0.02, -1), (1 - IN, 0.85, -1)], "earth"))
    side_wall.corners = [(p, n, c, 0.45 + 0.55 * p[1]) for p, n, c, _ in side_wall.corners]
    thing.add(side_wall)
    if side == "left":
        # A mirror turns triangles inside out.
        flat = [((-p[0], p[1], p[2]), (-n[0], n[1], n[2]), c, light) for p, n, c, light in thing.corners]
        thing.corners = [flat[i + k] for i in range(0, len(flat), 3) for k in (0, 2, 1)]
    return thing


def hang(seed):
    """What hangs below an island: earth and stone that become narrow, 1 m deep and stretched as it is needed."""
    rng = random.Random(seed)
    sides = 8

    def ring(r, y, much):
        return [(r * (1 + rng.uniform(-much, much)) * math.sin(math.tau * (i + 0.5) / sides) * 0.98, y + rng.uniform(-0.04, 0.04) * (much > 0),
            r * (1 + rng.uniform(-much, much)) * math.cos(math.tau * (i + 0.5) / sides) * 0.98) for i in range(sides)]

    low = (rng.uniform(-0.15, 0.15), -1, rng.uniform(-0.15, 0.15))
    shape = Shape().rings([[low], ring(0.4, -0.76, 0.2), ring(0.78, -0.42, 0.14), ring(0.96, -0.14, 0.03), ring(0.97, 0.0, 0)],
        ["earth-dark", "stone", "earth-dark", "earth"], 0)
    thing = drawn(shape)
    thing.corners = [(p, n, c, max(0.0, 0.42 + 0.42 * p[1])) for p, n, c, _ in thing.corners]
    under = [(sx * a, 0, sz * b) for sx, sz, a, b in ((1, 1, 0.75, 0.95), (1, 1, 0.95, 0.75), (1, -1, 0.95, 0.75), (1, -1, 0.75, 0.95),
        (-1, -1, 0.75, 0.95), (-1, -1, 0.95, 0.75), (-1, 1, 0.95, 0.75), (-1, 1, 0.75, 0.95))]
    flat = drawn(Shape().face(under[::-1], "earth-dark"))
    flat.corners = [(p, n, c, 0.3) for p, n, c, _ in flat.corners]
    return thing.add(flat)


def blade(angle, reach, high, width, color="tuft"):
    """A thick leaf with three sides, so that it is seen from everywhere."""
    a = math.radians(angle)
    out = (math.sin(a), 0, math.cos(a))
    side = (out[2] * width / 2, 0, -out[0] * width / 2)
    foot, tip = pack.times(out, 0.03), (out[0] * reach, high, out[2] * reach)
    middle = (out[0] * reach * 0.4, high * 0.62, out[2] * reach * 0.4)
    ring = [pack.plus(foot, side), pack.minus(foot, side), pack.plus(foot, pack.times(out, width * 0.45))]
    second = [pack.plus(middle, pack.times(side, 0.75)), pack.minus(middle, pack.times(side, 0.75)),
        pack.plus(middle, pack.times(out, width * 0.35))]
    return Shape().rings([ring, second, [tip]], color, 40) if pack.dot(pack.cross(side, out), (0, 1, 0)) > 0 else Shape().rings(
        [ring[::-1], second[::-1], [tip]], color, 40)


def tuft(count, high, seed):
    rng, shape = random.Random(seed), Shape()
    for i in range(count):
        shape.add(blade(360 * i / count + rng.uniform(-15, 15), rng.uniform(0.1, 0.24), high * rng.uniform(0.6, 1), 0.11))
    return shape


def flower():
    shape = tuft(3, 0.2, 5).tube([(0, 0, 0), (0.02, 0.2, 0), (0, 0.36, 0.02)], 0.018, "tuft", 5)
    for i in range(6):
        a = math.tau * i / 6
        shape.add(Shape().lathe([(0, -0.03), (0.055, 0), (0, 0.03)], "petal", 6, 80), (0.085 * math.sin(a), 0.38, 0.085 * math.cos(a) + 0.02))
    return shape.lathe([(0, 0.35), (0.055, 0.38), (0, 0.43)], "gold", 7, 80, bend=lambda p: (p[0], p[1], p[2] + 0.02))


# --- Things --------------------------------------------------------------------------------------------------------


def spring():
    """The foot and the coil of a spring, 0.2 m high, so that one can run onto it. The plate on top is a model of its own."""
    shape = Shape().lathe([(0, 0), (0.72, 0), (0.72, 0.05), (0.64, 0.09), (0, 0.09)], ["steel-dark", "steel-dark", "steel", "steel"], 20, 35)
    line = [(0.36 * math.cos(math.tau * k / 12), 0.0 + 0.2 * k / 36, 0.36 * math.sin(math.tau * k / 12)) for k in range(37)]
    return shape.tube(line, 0.04, "steel", 6)


def plate():
    shape = Shape().lathe([(0, -0.02), (0.66, -0.02), (0.72, 0.03), (0.7, 0.08), (0.54, 0.11)], ["red-dark", "red", "red", "red"], 24, 35)
    return shape.lathe([(0.54, 0.11), (0.48, 0.095), (0, 0.105)], "yellow", 24, 35)


def spikes():
    shape, rng = Shape().box((1.9, 0.12, 1.9), "steel-dark", (0, 0.06, 0), 0.05), random.Random(3)
    for x in range(-1, 2):
        for z in range(-1, 2):
            at = (x * 0.58, 0.11, z * 0.58)
            shape.add(Shape().lathe([(0.22, 0), (0.2, 0.05), (0, 0.72 + rng.uniform(-0.05, 0.05))], ["steel-dark", "steel"], 8, 40), at)
    return shape


def frame():
    """Two posts and a beam, from which something hangs 4 m above the ground and swings to the left and to the right."""
    shape = Shape().box((0.26, 0.26, 3.5), "wood", (0, 4.05, 0), 0.05)
    for side in (-1, 1):
        shape.box((0.24, 4.2, 0.24), "wood", (0, 2.1, side * 1.5), 0.05)
        shape.box((0.9, 0.2, 0.4), "wood-dark", (0, 0.1, side * 1.5), 0.05)
    return shape.lathe([(0.17, 3.8), (0.17, 3.98), (0, 3.98)], "steel-dark", 8, 20)


def chain(long):
    """Links from the origin down."""
    shape, n = Shape(), round(long / 0.2)
    for i in range(n):
        y = -(i + 0.5) * long / n
        line = [(0.055 * math.sin(a), y + 0.13 * math.cos(a), 0) for a in (math.tau * k / 8 for k in range(8))]
        link = Shape().tube(line, 0.022, "steel-dark", 5, closed=True)
        shape.add(link, turn=(0, 90 * (i % 2), 0))
    return shape


def coin():
    thing = quaternius("Coin", 0.42)
    thing.corners = [(p, n, "gold" if c == "gold" and abs(p[2]) > 0.05 else c, light) for p, n, c, light in thing.corners]
    return thing.moved((0, HANGS, 0))


def patch():
    """A place where the turf is lighter, as thin as a leaf."""
    rng, sides = random.Random(4), 11
    line = [(0.62 * rng.uniform(0.75, 1.1) * math.sin(math.tau * i / sides), 0.012, 0.5 * rng.uniform(0.75, 1.1) * math.cos(math.tau * i / sides))
        for i in range(sides)]
    shape = Shape()
    for a, b in zip(line, line[1:] + line[:1]):
        shape.face([(0, 0.012, 0), a, b], "turf")
    thing = drawn(shape)
    thing.corners = [(p, (0, 1, 0), c, 0.82) for p, _, c, _ in thing.corners]
    return thing


def sign():
    """An arrow on a post. Its runs of colour go over two cells of the picture."""
    names = {(0, 3): "yellow", (1, 0): "white", (2, 0): "steel", (2, 1): "steel-dark"}
    return load(kay / "blue/signage_arrow_stand_blue.gltf", Runs(8, 4, names)).moved(scale=0.9)


def flag(is_cloth):
    """The cloth of the flag, or all the rest."""
    thing, corners = kaykit("flag_C", 0.75, "red"), []
    for i in range(0, len(thing.corners), 3):
        three = thing.corners[i:i + 3]
        if (three[0][2] in ("red", "red-dark") and min(p[1] for p, *_ in three) > 1.2) == is_cloth:
            corners += three
    thing.corners = corners
    return thing


# So far above the ground hang those that somebody takes.
HANGS = 0.85
THINGS = {
    # Quarters of a cell of an island.
    "top": lambda: turf_light(drawn(Shape().face([(-1, 0, -1), (-1, 0, 1), (1, 0, 1), (1, 0, -1)], "turf"))),
    "cap-full": lambda: turf_light(drawn(top())),
    "cap-edge": lambda: cap("edge"),
    "cap-corner": lambda: cap("corner"),
    "cap-inner": lambda: cap("inner"),
    "wall-edge": lambda: wall("edge", 2),
    "wall-edge-b": lambda: wall("edge", 7, stones=[((0.93, -0.35, 0.3), 0.2), ((0.94, -0.62, 0.68), 0.13)]),
    "wall-corner": lambda: wall("corner", 4),
    "wall-inner": lambda: wall("inner"),
    "ramp-left": lambda: ramp("left"),
    "ramp-mid": lambda: ramp("mid"),
    "ramp-right": lambda: ramp("right"),
    "hang": lambda: hang(1),
    "hang-b": lambda: hang(4),
    "tuft": lambda: drawn(tuft(7, 0.32, 2)),
    "flower": lambda: drawn(flower()),
    "patch": lambda: patch(),
    "pebbles": lambda: Thing().add(pebble((0, 0.06, 0), 0.17, 3)).add(pebble((0.24, 0.03, 0.12), 0.1, 5)).add(pebble((-0.1, 0.03, 0.24), 0.08, 6)),
    # What moves.
    "platform": lambda: kaykit("platform_4x4x1", 0.75).moved((0, -0.75, 0)),
    "platform-small": lambda: kaykit("platform_2x2x1", 1.0).moved((0, -1.0, 0)).moved(scale=(1, 0.6, 1)),
    "platform-long": lambda: kaykit("platform_6x2x1", 0.75).moved((0, -0.75, 0)),
    "platform-red": lambda: kaykit("platform_2x2x1", 1.0, "red").moved((0, -1.0, 0)).moved(scale=(1, 0.5, 1)),
    "platform-arrow": lambda: kaykit("platform_arrow_4x4x1", 0.75, "yellow").moved((0, -0.75, 0)),
    "planks": lambda: kaykit("floor_wood_4x4", 0.75, folder="neutral").moved((0, -0.375, 0)),
    "planks-long": lambda: kaykit("floor_wood_2x6", 0.75, folder="neutral").moved((0, -0.375, 0)),
    "spring": lambda: drawn(spring()),
    "spring-top": lambda: drawn(plate()),
    # What hurts.
    "spikes": lambda: drawn(spikes()),
    "saw": lambda: quaternius("Hazard_Saw", 0.62),
    "saw-rail": lambda: drawn(Shape().box((1, 0.05, 0.16), "black", (0, 0.025, 0), 0)),
    "ball": lambda: quaternius("SpikyBall", 1.15),
    "chain": lambda: drawn(chain(3)),
    "frame": lambda: drawn(frame()),
    # What somebody collects or reaches.
    "coin": coin,
    "gem-blue": lambda: quaternius("Gem_Blue", 0.42).moved((0, HANGS, 0)),
    "gem-green": lambda: quaternius("Gem_Green", 0.42).moved((0, HANGS, 0)),
    "gem-pink": lambda: quaternius("Gem_Pink", 0.42).moved((0, HANGS, 0)),
    "star": lambda: quaternius("Star", 0.68).moved((0, HANGS, 0)),
    "heart": lambda: quaternius("Heart", 0.55).moved((0, HANGS, 0)),
    "key": lambda: quaternius("Key", 0.5).grounded(True).moved((0, HANGS - 0.24, 0)),
    "flag-pole": lambda: flag(False),
    "flag": lambda: flag(True),
    "goal": lambda: kaykit("signage_finish", 0.85, folder="neutral"),
    "hoop": lambda: kaykit("hoop", 0.75, "yellow"),
    "arrow-sign": lambda: sign(),
    # What stands around.
    "crate": lambda: quaternius("Cube_Crate", 0.6).grounded(),
    "bricks": lambda: quaternius("Cube_Bricks", 0.6).grounded(),
    "block": lambda: quaternius("Cube_Question", 0.6).grounded(),
    "cloud": lambda: quaternius("Cloud_2", 1.0).grounded(True),
    "cloud-small": lambda: quaternius("Cloud_1", 0.8).grounded(True),
    "pipe": lambda: quaternius("Pipe_End", 0.75).grounded(),
    "tower": lambda: quaternius("Tower", 0.75).grounded(),
}

if __name__ == "__main__":
    pack.ship(PIECE, "platforms", THINGS, Palette(COLORS), KINDS, WANTED)
