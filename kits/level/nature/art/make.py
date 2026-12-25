"""Makes the models, pictures and prefabs of `level/nature`. Needs Pillow, and `tidy` built with
`cargo build --release -p agentengine-animation --example tidy --features tidy`.

    python3 make.py RAW [NAME ..]     RAW holds the folders of the packs as they were downloaded

What comes from a pack gets colours of the palette below and a size for persons of 1.8 m. Mushrooms, flowers, ferns, logs,
fences, bridges, signs and what belongs to a camp are drawn here.
"""
import math
import pathlib
import random
import sys

import pack
from pack import Palette, Runs, Shape, Thing, drawn, load

PIECE = pathlib.Path(__file__).resolve().parent.parent
RAW = pathlib.Path(sys.argv[1])
WANTED = sys.argv[2:]

COLORS = {
    "leaf": ("#a9d24a", "#4f9f38", "#23683a"),
    "leaf-dark": ("#86c655", "#35904c", "#1b6147"),
    "leaf-pale": ("#c6d670", "#829f45", "#4c6c38"),
    "leaf-flat": ("#b4d24f", "#5c9c36", "#2f6b34"),
    "needles": ("#6db57c", "#2f7f5a", "#1a5144"),
    "bush": ("#9ecc4c", "#46953a", "#256b37"),
    "hedge": ("#8dc34a", "#3f8f3b", "#276935"),
    "fern": ("#a2d05a", "#4b9a41", "#2b6b38"),
    "blade": ("#bfdb62", "#69a63f", "#3b7434"),
    "bark": ("#a9714e", "#80503a", "#593630"),
    "bark-dark": ("#7b6259", "#54413f", "#372b2f"),
    "wood": ("#cf9563", "#a56a45", "#774834"),
    "wood-dark": ("#a06b48", "#7a4c38", "#56342d"),
    "wood-end": ("#efcf9d", "#d8a970", "#b98350"),
    "rock": ("#c9cfd3", "#8f99a2", "#5c6670"),
    "rock-dark": ("#949da7", "#636e7a", "#404a56"),
    "iron": ("#59606d", "#363c48", "#22262f"),
    "moss": ("#a8c653", "#6c9a3c", "#456f34"),
    "red": ("#f2685c", "#d63d3f", "#a02837"),
    "orange": ("#f79a45", "#e56f2e", "#a8452a"),
    "yellow": ("#ffe06b", "#fbbd3b", "#d98a2b"),
    "blue": ("#8fb4f2", "#5b78d8", "#4152a8"),
    "violet": ("#c89af0", "#9562cf", "#66409c"),
    "pink": ("#ffb7c5", "#f07f9c", "#bf4f7c"),
    "white": ("#ffffff", "#e9ecec", "#b9c3cc"),
    "cream": ("#fbf0d6", "#ecd6ab", "#c3a47c"),
    "brown": ("#d99a5b", "#b06a3c", "#7c4530"),
    "cloth": ("#f0885f", "#d9583f", "#a03b38"),
    "cloth-pale": ("#f7e3bd", "#e3c08d", "#b98c62"),
    "water": ("#8fe3ee", "#4fb0d6", "#3879b0"),
    "glow": ("#fff6cf", "#ffd675", "#ffab49"),
    "coal": ("#5a4a4a", "#362d31", "#221d22"),
}
LEAVES = ["leaf", "leaf-dark", "leaf-pale", "leaf-flat", "bush", "hedge", "fern", "blade", "moss"]
SNOW = ("#ffffff", "#e6eff7", "#b4c8dc")
SEASONS = {
    "summer": {},
    "autumn": {
        "leaf": ("#f7a63c", "#dd6a2b", "#94392c"), "leaf-dark": ("#ee6d48", "#c23c35", "#7c2736"),
        "leaf-pale": ("#ffd95a", "#eaa52e", "#a8662a"), "leaf-flat": ("#f8c04a", "#dc8429", "#93502a"),
        "needles": ("#7fae6c", "#45794c", "#274f3f"), "bush": ("#dcb04a", "#b0702f", "#75452b"),
        "hedge": ("#b9b44c", "#80803a", "#545a32"), "fern": ("#d9a94e", "#a96a32", "#70452c"),
        "blade": ("#ddc76a", "#b3943f", "#7a6433"), "moss": ("#b9b050", "#85803a", "#5a5a32"),
    },
    "winter": {
        **{name: ("#ffffff", "#dfe9f2", "#93aabb") for name in LEAVES},
        "leaf-dark": ("#ffffff", "#d6e4ee", "#87a2b0"), "leaf-pale": ("#ffffff", "#e6e9ea", "#a2a69a"),
        "needles": ("#ffffff", "#ffffff", "#e3eef6", "#6f9d97", "#2f6a60", "#1c4a47"),
        "blade": ("#eef3f2", "#c3c9b4", "#8f9780"), "fern": ("#f2f6f6", "#bccbc0", "#7f978c"),
        "rock": ("#ffffff", "#c2ccd6", "#6b7683"), "rock-dark": ("#f4f8fb", "#7f8b98", "#454f5c"),
        "bark": ("#a08a80", "#75605a", "#514243"), "water": ("#eaf7fc", "#b5dbec", "#83b0cf"),
    },
    "spring": {
        "leaf": ("#ffd9e6", "#f59dbd", "#b8628f"), "leaf-dark": ("#c3e56c", "#6cb84a", "#35803f"),
        "leaf-pale": ("#fff3f4", "#f4c9d6", "#bb8ba3"), "leaf-flat": ("#cfe66a", "#85bd43", "#46863a"),
        "needles": ("#84c97f", "#3c9462", "#1f6049"), "bush": ("#bfe064", "#66ad40", "#357d3b"),
        "hedge": ("#abd859", "#58a641", "#33783a"), "fern": ("#c1e36c", "#66ae49", "#38793b"),
        "blade": ("#d3ea74", "#80ba47", "#478339"),
    },
}

folder = {
    "forest": next(RAW.glob("kaykit/dl/kaykit-forest/x/*/Assets/gltf")),
    "park": next(RAW.glob("worlds/dl/t-pretty-park/*/Assets/gltf")),
    "play": next(RAW.glob("worlds/dl/t-fun-playground/*/Assets/gltf")),
    "night": next(RAW.glob("kaykit/dl/halloween-bits/x/*/Assets/gltf")),
}
runs = {
    "forest": {(0, 0): "leaf", (0, 1): "bark", (0, 2): "rock"},
    "park": {(0, 1): "bush", (1, 1): "leaf-dark", (7, 0): "wood", (2, 0): "rock", (1, 0): "iron", (1, 3): "water",
        (0, 3): "glow"},
    "play": {(5, 0): "wood", (6, 0): "bark", (6, 2): "leaf-pale"},
    "night": {(7, 1): "bark-dark", (0, 1): "needles", (1, 0): "iron", (3, 0): "rock", (2, 3): "glow", (2, 0): "iron",
        (7, 0): "orange"},
}


def take(which, name, scale, **colors):
    """A thing of a pack, in the size it has here, with other names for some colours: `leaf="needles"`."""
    thing = load(folder[which] / f"{name}.gltf", Runs(8, 4, runs[which]))
    return thing.named({k.replace("_", "-"): v for k, v in colors.items()}).moved(scale=scale).grounded()


# --- Drawn here ----------------------------------------------------------------------------------------------------


def turned(shape, turn=0.0, at=(0, 0, 0), scale=1.0, tilt=0.0):
    return drawn(shape).moved(at, turn, scale, tilt)


def leaf(points, width, color, fold=0.25):
    """A long leaf along points, folded in its middle, that can be seen from both sides."""
    shape, n = Shape(), len(points) - 1
    sides = []
    for i, p in enumerate(points):
        way = pack.unit(pack.minus(points[min(i + 1, n)], points[max(i - 1, 0)]))
        side = pack.unit(pack.cross(way, (0, 1, 0)) if abs(way[1]) < 0.999 else (1, 0, 0))
        up = pack.cross(side, way)
        w = width * (1.0 if n == 1 else math.sin(math.pi * (0.22 + 0.78 * i / n)) ** 0.8) / 2 if i < n else 0
        left = pack.plus(p, pack.plus(pack.times(side, -w), pack.times(up, w * fold)))
        right = pack.plus(p, pack.plus(pack.times(side, w), pack.times(up, w * fold)))
        sides.append((left, p, right))
    for a, b in zip(sides, sides[1:]):
        for k in (0, 1):
            quad = [a[k], a[k + 1], b[k + 1], b[k]] if b[0] != b[2] else [a[k], a[k + 1], b[1]]
            shape.face(quad, color, 60).face(quad[::-1], color, 60)
    return shape


def curve(angle, reach, high, droop, steps=4, foot=0.02):
    """Points of a leaf that grows from the middle to one side and bends down."""
    a = math.radians(angle)
    line = []
    for i in range(steps + 1):
        t = i / steps
        out = foot + reach * t
        line.append((math.sin(a) * out, high * (1 - (1 - t) ** 2) - droop * t ** 3, math.cos(a) * out))
    return line


def tuft(count, reach, high, droop, width, color, seed, steps=3):
    rng, shape = random.Random(seed), Shape()
    for i in range(count):
        angle = 360 * i / count + rng.uniform(-20, 20)
        size = rng.uniform(0.65, 1.0)
        shape.add(leaf(curve(angle, reach * size * rng.uniform(0.5, 1), high * size, droop * size, steps), width, color))
    return shape


def flowers(head, count, high, spread, seed, petals):
    """A bunch of flowers with a few leaves around their feet."""
    rng, thing = random.Random(seed), Thing()
    thing.add(drawn(tuft(5, 0.17, 0.17, 0.05, 0.07, "blade", seed)))
    for i in range(count):
        a, r = 2.4 * i + rng.uniform(-0.3, 0.3), spread * math.sqrt((i + 0.5) / count)
        x, z, h = r * math.sin(a), r * math.cos(a), high * rng.uniform(0.7, 1.0)
        top = (x * 1.25, h, z * 1.25)
        thing.add(drawn(Shape().tube([(x * 0.6, 0, z * 0.6), (x * 1.1, h * 0.55, z * 1.1), top], 0.011, "blade", 4)))
        thing.add(drawn(head(petals[i % len(petals)])), top, rng.uniform(0, 360), rng.uniform(0.85, 1.15),
            rng.uniform(5, 28))
    return thing


def daisy(color):
    shape = Shape()
    for i in range(7):
        a, b = math.tau * (i - 0.36) / 7, math.tau * (i + 0.36) / 7
        c, outer = (a + b) / 2, 0.078
        ring = [(0, 0.012, 0), (outer * math.sin(a), 0.026, outer * math.cos(a)),
            (outer * 1.15 * math.sin(c), 0.024, outer * 1.15 * math.cos(c)), (outer * math.sin(b), 0.026, outer * math.cos(b))]
        shape.face(ring, color, 30).face(ring[::-1], color, 30)
    middle = "yellow" if color != "yellow" else "brown"
    return shape.lathe([(0.036, 0.008), (0.03, 0.035), (0, 0.045)], middle, 6)


def tulip(color):
    return Shape().lathe([(0, -0.012), (0.044, 0.022), (0.046, 0.07), (0.03, 0.11), (0, 0.085)], color, 6, 60)


def bell(color):
    shape = Shape()
    for i, (y, count) in enumerate(((-0.01, 2), (-0.075, 3))):
        for k in range(count):
            a = math.tau * (k / count + i / 4)
            shape.add(Shape().lathe([(0, -0.03), (0.042, -0.042), (0.03, 0.0), (0, 0.022)], color, 5),
                (0.048 * math.sin(a), y, 0.048 * math.cos(a)))
    return shape.lathe([(0.024, 0.01), (0.014, 0.045), (0, 0.06)], color, 5)


def mushroom(high, cap, color, dots, seed=1, stem="cream"):
    shape = Shape().lathe([(0, 0), (0.30 * cap, 0), (0.22 * cap, high * 0.35), (0.2 * cap, high * 0.8), (0, high * 0.82)],
        stem, 10)
    top = high * 0.72
    shape.lathe([(0.2 * cap, top + 0.05 * cap), (0.95 * cap, top - 0.02 * cap)], "cream", 14, 40)
    outline = [(0.95 * cap, top - 0.02 * cap), (cap, top + 0.12 * cap), (0.88 * cap, top + 0.42 * cap),
        (0.55 * cap, top + 0.68 * cap), (0, top + 0.8 * cap)]
    shape.lathe(outline, color, 14, 60)
    rng = random.Random(seed)
    for i in range(dots):
        t = (i + 0.5) / dots
        a, tilt = 2.4 * i, math.radians(18 + 62 * t)
        r, y = cap * 0.98 * math.sin(tilt), top + 0.05 * cap + cap * 0.76 * math.cos(tilt)
        size = cap * rng.uniform(0.1, 0.17)
        dot = Shape().lathe([(size, -0.2 * size), (size * 0.8, 0.35 * size), (0, 0.55 * size)], "white", 7, 70)
        shape.add(dot, (r * math.sin(a), y, r * math.cos(a)), (math.degrees(tilt), math.degrees(a), 0))
    return shape


def trunk(long, radius, color="bark", sides=10, seed=3, moss=False):
    """A log that lies along X, with its rings at both ends."""
    rng = random.Random(seed)
    bumps = [rng.uniform(0.9, 1.08) for _ in range(sides)]
    shape = Shape()

    def ring(x, k):
        return [(x, radius * (1 + k * bumps[i] * math.cos(math.tau * i / sides)),
            radius * k * bumps[i] * math.sin(math.tau * i / sides)) for i in range(sides)]

    ends = [ring(-long / 2, 0.93), ring(-long / 2 + 0.05, 1.0), ring(0, 0.96), ring(long / 2 - 0.05, 1.0),
        ring(long / 2, 0.93)]
    shape.rings(ends, color, 50)
    for x, end, way in ((-long / 2, ends[0], -1), (long / 2, ends[-1], 1)):
        parts = [end] + [[(x + way * d, radius + (p[1] - radius) * k, p[2] * k) for p in end]
            for k, d in ((0.8, 0), (0.78, -0.012), (0.5, -0.012), (0.48, 0), (0.0, 0))]
        parts[-1] = [(x, radius, 0)]
        if way < 0:
            parts = [part[::-1] for part in parts]
        shape.rings(parts, [color, "wood-end", "wood-end", "wood", "wood-end"], 20)
    if moss:
        # It lies over the top, wide here and narrow there.
        cap = []
        for i in range(9):
            x = long * (0.62 * i / 8 - 0.34)
            wide = (0.05, 0.6, 0.75, 1.0, 0.7, 0.95, 0.8, 0.5, 0.05)[i]
            lean = 0.12 * (-1) ** i
            cap.append([(x, radius * (1 + 1.045 * math.cos(a)), radius * 1.045 * math.sin(a))
                for a in (lean + wide * k / 2 for k in range(-2, 3))])
        shape.rings(cap, "moss", 70, around=False)
    return shape


def stump(radius, high, seed=5):
    rng = random.Random(seed)
    sides = 12
    root = [1.0 + (0.45 if i % 4 == 1 else 0.0) + rng.uniform(-0.05, 0.05) for i in range(sides)]

    def ring(k, y, much):
        return [(radius * k * (1 + (root[i] - 1) * much) * math.sin(math.tau * i / sides), y,
            radius * k * (1 + (root[i] - 1) * much) * math.cos(math.tau * i / sides)) for i in range(sides)]

    shape = Shape().rings([ring(1.35, 0, 1), ring(1.1, high * 0.25, 0.6), ring(1.0, high * 0.6, 0.1), ring(1.0, high, 0)],
        "bark", 50)
    return shape.rings([ring(1, high, 0), ring(0.86, high, 0), ring(0.83, high - 0.012, 0), ring(0.5, high - 0.012, 0),
        ring(0.47, high, 0), [(0, high, 0)]], ["bark", "wood-end", "wood-end", "wood", "wood-end"], 20)


def plank(size, at=(0, 0, 0), turn=(0, 0, 0), color="wood", bevel=0.02):
    return Shape().add(Shape().box(size, color, bevel=bevel), at, turn)


def post(radius, high, color="wood-dark", at=(0, 0, 0), sides=8):
    return Shape().add(Shape().lathe([(0, 0), (radius * 1.05, 0), (radius, high - radius * 0.5), (radius * 0.6, high), (0, high)],
        [color, color, "wood-end", "wood-end"], sides, 40), at)


def fence(long, first=True, last=False, broken=False):
    """Two rails between posts, 1.05 m high. It goes along X, and the post stands at its left end."""
    shape = Shape()
    if first:
        shape.add(post(0.085, 1.05, at=(-long / 2, 0, 0)))
    if last:
        shape.add(post(0.085, 1.05, at=(long / 2, 0, 0)))
    shape.add(post(0.075, 0.98))
    for i, (y, lean) in enumerate(((0.42, 1.2), (0.8, -1.0))):
        if broken and i:
            shape.add(plank((long * 0.42, 0.13, 0.055), (-long * 0.29, y - 0.02, 0.06), (0, 0, -4), "wood"))
            shape.add(plank((long * 0.44, 0.13, 0.055), (long * 0.22, 0.24, 0.13), (12, 5, -27), "wood"))
        else:
            shape.add(plank((long, 0.13, 0.055), (0, y, 0.06), (0, 0, lean), "wood"))
    return shape


def gate():
    """The leaf of a gate, 1.5 m wide, that turns around its left side."""
    shape = Shape()
    for y in (0.3, 0.62, 0.9):
        shape.add(plank((1.36, 0.11, 0.045), (0.7, y, 0)))
    for x in (0.08, 1.33):
        shape.add(plank((0.11, 0.86, 0.06), (x, 0.58, 0.012), color="wood-dark"))
    return shape.add(plank((1.36, 0.09, 0.04), (0.7, 0.6, 0.035), (0, 0, 24), "wood-dark"))


def bridge(long, wide=2.2, rise=0.45):
    """Planks over two beams, in an arch along Z, with a rail at each side."""
    shape, n = Shape(), round(long / 0.4)
    rng = random.Random(4)

    def arch(z):
        return rise * (1 - (2 * z / long) ** 2)

    def slope(z):
        return math.degrees(math.atan(-8 * rise * z / long ** 2))

    for i in range(n):
        z = (i + 0.5) * long / n - long / 2
        shape.add(plank((wide + rng.uniform(-0.06, 0.06), 0.09, long / n - 0.035), (rng.uniform(-0.02, 0.02), arch(z) + 0.045, z),
            (-slope(z), rng.uniform(-1, 1), 0), "wood" if i % 5 else "wood-dark"))
    steps = [long * (k / 10 - 0.5) for k in range(11)]
    for x in (-wide / 2 + 0.22, wide / 2 - 0.22):
        rings = [[(x - 0.09, arch(z) - 0.22, z), (x + 0.09, arch(z) - 0.22, z), (x + 0.09, arch(z), z), (x - 0.09, arch(z), z)]
            for z in steps]
        shape.rings(rings, "wood-dark", 30)
        shape.face(rings[0][::-1], "wood-dark").face(rings[-1], "wood-dark")
    count = max(3, round(long / 1.9) + 1)
    for side in (-1, 1):
        x = side * (wide / 2 - 0.06)
        places = [long * (k / (count - 1) - 0.5) * 0.94 for k in range(count)]
        for z in places:
            shape.add(post(0.075, 1.32, at=(x, arch(z) - 0.25, z)))
        shape.tube([(x, arch(z) + 0.98, z) for z in steps[:1] + steps[1:-1] + steps[-1:]], 0.05, "wood", 6)
        shape.tube([(x, arch(z) + 0.55, z) for z in steps], 0.035, "wood", 6)
    return shape


def campfire():
    shape, rng = Shape(), random.Random(9)
    for i in range(9):
        a = math.tau * i / 9
        r = rng.uniform(0.1, 0.14)
        stone = Shape().lathe([(0, 0), (r * 1.1, 0.0), (r * 1.15, r * 0.8), (r * 0.6, r * 1.45), (0, r * 1.5)], "rock-dark", 6, 0)
        shape.add(stone, (0.5 * math.sin(a), 0, 0.5 * math.cos(a)), (0, rng.uniform(0, 360), 0))
    shape.lathe([(0.42, 0.0), (0.3, 0.04), (0, 0.06)], "coal", 9)
    for i in range(5):
        a = math.tau * (i + 0.3) / 5
        shape.tube([(0.36 * math.sin(a), 0.05, 0.36 * math.cos(a)), (-0.05 * math.sin(a), 0.42, -0.05 * math.cos(a))],
            [0.055, 0.042], "bark", 6)
    return shape


def tent():
    """For two persons, 2.1 m wide and 2.6 long, open at the front."""
    shape = Shape()
    long, wide, high = 2.6, 1.15, 1.72
    front, back = -long / 2, long / 2
    # The sides sag a little, and have a thickness.
    line = [(1.0, 0.0), (0.74, 0.36), (0.46, 0.82), (0.0, high)]

    def sheet(inset, z):
        return [(x * wide * side - side * inset * (0 if x == 0 else 1), max(y - inset * 0.9, 0), z)
            for side in (1, -1) for x, y in (line if side > 0 else line[::-1][1:])]

    zs = (front - 0.1, front + 0.5, 0.2, back)
    outer = [[(x, y - (0.05 if z in zs[1:3] and y > 1 else 0), z) for x, y, _ in sheet(0, z)] for z in zs]
    inner = [[(x, y - (0.05 if z in zs[1:3] and y > 1 else 0), z) for x, y, _ in sheet(0.06, z)] for z in zs]
    shape.rings(outer, "cloth", 40, around=False)
    shape.rings(inner[::-1], "cloth-pale", 40, around=False)
    shape.rings([inner[0], outer[0]], "cloth-pale", 0, around=False)
    shape.rings([outer[-1], inner[-1]], "cloth-pale", 0, around=False)
    # Its back is closed, and at the front hang two flaps that are tied open.
    wall = [(x * 0.985, y * 0.985, back - 0.08) for x, y, _ in outer[-1]]
    for i in range(1, len(wall) - 1):
        shape.face([wall[0], wall[i], wall[i + 1]], "cloth", 0).face([wall[0], wall[i + 1], wall[i]], "cloth-pale", 0)
    for side in (-1, 1):
        flap = [(side * 1.09, 0.02, front), (side * 0.72, 0.02, front - 0.1), (side * 0.42, 0.72, front - 0.08),
            (side * 0.12, 1.42, front), (side * 0.5, 0.78, front)]
        flap = flap if side > 0 else flap[::-1]
        shape.face(flap[::-1], "cloth-pale", 0).face(flap, "cloth", 0)
    for z in (front - 0.05, back - 0.02):
        shape.add(post(0.045, high + 0.22, at=(0, 0, z), sides=6))
    for x, z in ((1.5, front - 0.4), (-1.5, front - 0.4), (1.5, back + 0.3), (-1.5, back + 0.3)):
        shape.tube([(x * 0.62, 0.62, front if z < 0 else back), (x, 0.03, z)], 0.012, "cream", 4)
        shape.add(post(0.03, 0.2, at=(x, -0.02, z), sides=5))
    return shape


def bedroll():
    shape = Shape()
    shape.box((0.78, 0.07, 1.9), "cloth-pale", (0, 0.035, 0), 0.03)
    shape.box((0.82, 0.09, 1.25), "blue", (0, 0.07, 0.31), 0.035)
    shape.box((0.82, 0.1, 0.2), "white", (0, 0.072, -0.33), 0.035)
    return shape.box((0.56, 0.13, 0.3), "cream", (0, 0.12, -0.7), 0.05)


def sign():
    shape = Shape().add(post(0.07, 1.5, at=(0, 0, 0.05)))
    shape.add(plank((1.15, 0.5, 0.06), (0, 1.12, -0.03), (0, 0, 1.5)))
    return shape.add(plank((1.0, 0.05, 0.03), (0, 1.33, -0.075), (0, 0, 1.5), "wood-dark", 0.01)).add(
        plank((1.0, 0.05, 0.03), (0, 0.91, -0.075), (0, 0, 1.5), "wood-dark", 0.01))


def arrow(high, turn, color="wood"):
    """One board of a signpost, that points to +X before it is turned."""
    long, tall, deep = 0.95, 0.26, 0.055
    line = [(-0.12, -tall / 2), (long - 0.2, -tall / 2), (long, 0), (long - 0.2, tall / 2), (-0.12, tall / 2), (-0.06, 0)]
    front = [(x, y, deep / 2) for x, y in line]
    back = [(x, y, -deep / 2) for x, y in line]
    shape = Shape()
    for side in (front, back[::-1]):
        shape.face(side[:1] + side[1:4] + side[4:], color) if side is front else shape.face(side, color)
    for i in range(6):
        k = (i + 1) % 6
        shape.face([front[k], front[i], back[i], back[k]], "wood-end")
    return Shape().add(shape, (0.0, high, 0.0), (0, turn, 0))


def signpost():
    shape = Shape().add(post(0.075, 2.25))
    boards = Shape().add(arrow(1.95, 14)).add(arrow(1.62, 196, "wood")).add(arrow(1.3, 104))
    return shape.add(boards)


def well():
    shape = Shape()
    rng = random.Random(2)
    for row in range(3):
        for i in range(10):
            a = math.tau * (i + row * 0.5) / 10
            size = (0.57 + rng.uniform(-0.02, 0.02), 0.3, 0.24)
            shape.add(Shape().box(size, "rock" if (i + row) % 3 else "rock-dark", bevel=0.04),
                (0.86 * math.sin(a), 0.15 + row * 0.285, 0.86 * math.cos(a)), (0, math.degrees(a), 0))
    shape.lathe([(0.78, 0.45), (0, 0.46)], "water", 12)
    for x in (-0.92, 0.92):
        shape.add(post(0.075, 2.1, at=(x, 0, 0)))
    shape.tube([(-1.05, 1.62, 0), (1.05, 1.62, 0)], 0.055, "wood-dark", 7)
    for side in (-1, 1):
        for k in range(4):
            t = (k + 0.5) / 4
            shape.add(plank((2.5, 0.05, 0.3), (0, 2.62 - 0.62 * t, side * (0.08 + 0.86 * t)), (side * 36, 0, 0),
                "wood" if (k + side) % 2 else "wood-dark"))
    shape.tube([(0.12, 1.6, 0), (0.12, 1.05, 0)], 0.015, "cream", 5)
    return shape.lathe([(0.11, 0.78), (0.15, 1.02), (0.12, 1.02), (0.1, 0.84), (0, 0.84)], "wood", 9, 30,
        bend=lambda p: (p[0] + 0.12, p[1], p[2]))


def lily():
    shape = Shape()
    rng = random.Random(6)
    for x, z, r in ((0, 0, 0.34), (0.55, 0.28, 0.25), (-0.12, 0.62, 0.21)):
        turn = rng.uniform(0, math.tau)
        rim = [(x + r * math.sin(turn + math.tau * k / 11 * 0.94), 0.025, z + r * math.cos(turn + math.tau * k / 11 * 0.94))
            for k in range(12)]
        for a, b in zip(rim, rim[1:]):
            shape.face([(x, 0.012, z), a, b], "fern", 30)
    head = Shape()
    for ring, (count, tilt, long) in enumerate(((7, 32, 0.15), (5, 58, 0.12))):
        for k in range(count):
            a = 360 * (k + ring * 0.5) / count
            out, up = long * math.cos(math.radians(tilt)), long * math.sin(math.radians(tilt))
            line = [(0, 0.01, 0), (0, up * 0.7, out * 0.6), (0, up, out)]
            head.add(leaf(line, 0.075, "pink"), turn=(0, a, 0))
    head.lathe([(0.025, 0.03), (0.018, 0.07), (0, 0.075)], "yellow", 6)
    return shape.add(head, (0.03, 0.02, -0.02))


def reeds():
    rng, shape = random.Random(12), tuft(12, 0.34, 1.25, 0.12, 0.055, "blade", 12, 4)
    for i in range(4):
        a, h = 1.7 * i + 0.4, rng.uniform(1.15, 1.5)
        x, z = 0.13 * math.sin(a), 0.13 * math.cos(a)
        shape.tube([(x * 0.5, 0, z * 0.5), (x * 1.6, h, z * 1.6)], 0.012, "blade", 4)
        shape.add(Shape().lathe([(0, -0.02), (0.035, 0), (0.038, 0.17), (0.02, 0.21), (0, 0.21)], "wood-dark", 7), (x * 1.6, h, z * 1.6))
    return shape


def fern():
    shape = Shape()
    for i in range(8):
        a = 45 * i + (9 if i % 2 else -4)
        size = 1.0 if i % 2 else 0.8
        line = curve(a, 0.62 * size, 0.52 * size, 0.42 * size, 7)
        shape.add(leaf(line, 0.2 * size, "fern", 0.35))
    return shape


def berries():
    """A bush with red berries on what can be seen of it."""
    bush, rng = take("forest", "Bush_1_E_Color1", 0.62, leaf="bush"), random.Random(8)
    low, high = bush.bounds()
    corners = [c for c in bush.corners if c[1][1] > -0.1 and c[0][1] > high[1] * 0.25]
    thing, places = Thing().add(bush), []
    while len(places) < 22:
        p, n, _, _ = rng.choice(corners)
        if all(math.dist(p, q) > 0.17 for q in places):
            places.append(p)
            ball = drawn(Shape().lathe([(0, -0.045), (0.042, -0.018), (0.042, 0.018), (0, 0.045)], "red", 6))
            thing.add(ball, pack.plus(p, pack.times(n, 0.012)))
    return thing


THINGS = {
    # Trees. The number behind it is the scale of the file of the pack.
    "oak-small": lambda: take("forest", "Tree_1_A_Color1", 1.0),
    "oak": lambda: take("forest", "Tree_1_B_Color1", 1.05),
    "oak-big": lambda: take("forest", "Tree_1_C_Color1", 1.0),
    "beech-small": lambda: take("park", "tree", 1.15, wood="bark"),
    "beech": lambda: take("park", "tree_large", 1.2, wood="bark"),
    "poplar-small": lambda: take("play", "tree_small", 1.25),
    "poplar": lambda: take("play", "tree_large", 1.5),
    "acacia-small": lambda: take("forest", "Tree_3_B_Color1", 1.1, leaf="leaf-flat"),
    "acacia": lambda: take("forest", "Tree_3_A_Color1", 1.3, leaf="leaf-flat"),
    "acacia-big": lambda: take("forest", "Tree_3_C_Color1", 1.2, leaf="leaf-flat"),
    "pine-small": lambda: take("night", "tree_pine_orange_small", 1.0, bark_dark="bark"),
    "pine": lambda: take("night", "tree_pine_orange_medium", 1.0, bark_dark="bark"),
    "pine-big": lambda: take("night", "tree_pine_orange_large", 1.05, bark_dark="bark"),
    "dead-tree-small": lambda: take("night", "tree_dead_small", 1.0),
    "dead-tree": lambda: take("night", "tree_dead_medium", 1.0),
    "dead-tree-big": lambda: take("night", "tree_dead_large", 1.0),
    # Bushes and what is lower.
    "bush-small": lambda: take("forest", "Bush_1_B_Color1", 0.75, leaf="bush"),
    "bush": lambda: take("forest", "Bush_1_E_Color1", 0.7, leaf="bush"),
    "bush-big": lambda: take("forest", "Bush_1_G_Color1", 0.7, leaf="bush"),
    "bush-flat": lambda: take("forest", "Bush_3_B_Color1", 0.7, leaf="bush"),
    "bush-berries": berries,
    "hedge": lambda: take("park", "hedge_straight", 0.75, bush="hedge").grounded(True),
    "hedge-long": lambda: take("park", "hedge_straight_long", 0.75, bush="hedge").grounded(True),
    "hedge-corner": lambda: take("park", "hedge_corner", 0.75, bush="hedge"),
    "fern": lambda: drawn(fern()),
    "tall-grass": lambda: drawn(tuft(16, 0.36, 0.72, 0.2, 0.075, "blade", 3, 4)),
    "reeds": lambda: drawn(reeds()),
    "lily-pads": lambda: drawn(lily()),
    "daisies": lambda: flowers(daisy, 6, 0.34, 0.2, 1, ["white"]),
    "sunflowers": lambda: flowers(daisy, 6, 0.36, 0.2, 2, ["yellow"]),
    "tulips": lambda: flowers(tulip, 6, 0.36, 0.19, 3, ["red", "red", "yellow", "pink"]),
    "bluebells": lambda: flowers(bell, 6, 0.4, 0.19, 4, ["blue", "violet"]),
    "mushroom": lambda: drawn(mushroom(0.3, 0.17, "red", 9)),
    "mushrooms": lambda: Thing().add(drawn(mushroom(0.24, 0.13, "brown", 0))).add(
        drawn(mushroom(0.17, 0.1, "brown", 0)), (0.2, 0, 0.07), 40, 1, 6).add(
        drawn(mushroom(0.12, 0.08, "brown", 0)), (0.06, 0, 0.19), 0, 1, 8).add(
        drawn(mushroom(0.1, 0.07, "brown", 0)), (-0.14, 0, 0.13), 0, 1, -8),
    "mushroom-giant": lambda: drawn(mushroom(2.5, 1.35, "red", 13, 4)),
    # Stone and dead wood.
    "stone": lambda: take("forest", "Rock_3_B_Color1", 0.55),
    "rock": lambda: take("forest", "Rock_3_G_Color1", 0.75),
    "rock-tall": lambda: take("forest", "Rock_3_K_Color1", 0.75),
    "boulder": lambda: take("forest", "Rock_3_M_Color1", 0.8),
    "boulder-big": lambda: take("forest", "Rock_3_Q_Color1", 0.95),
    "crag": lambda: take("forest", "Rock_1_K_Color1", 0.9, rock="rock-dark"),
    "crag-tall": lambda: take("forest", "Rock_1_O_Color1", 1.05, rock="rock-dark"),
    "crag-wide": lambda: take("forest", "Rock_1_M_Color1", 1.0, rock="rock-dark"),
    "log": lambda: drawn(trunk(2.6, 0.26, moss=True)),
    "log-seat": lambda: drawn(trunk(1.6, 0.21, seed=8)),
    "stump": lambda: drawn(stump(0.34, 0.42)),
    "stump-big": lambda: drawn(stump(0.62, 0.55, 7)),
    "wood-pile": lambda: Thing().add(turned(trunk(1.3, 0.14, sides=8))).add(
        turned(trunk(1.3, 0.14, sides=8, seed=4)), (0.02, 0, 0.29)).add(
        turned(trunk(1.3, 0.14, sides=8, seed=5)), (-0.03, 0, -0.29)).add(
        turned(trunk(1.3, 0.14, sides=8, seed=6)), (0.03, 0.245, 0.145)).add(
        turned(trunk(1.3, 0.14, sides=8, seed=7)), (0, 0.245, -0.145)).add(
        turned(trunk(1.3, 0.14, sides=8, seed=8)), (-0.02, 0.49, 0)),
    # Ways and fences.
    "path-1": lambda: take("night", "path_A", 0.8).grounded(True),
    "path-2": lambda: take("night", "path_B", 0.8).grounded(True),
    "path-3": lambda: take("night", "path_C", 0.8).grounded(True),
    "path-4": lambda: take("night", "path_D", 0.8).grounded(True),
    "fence": lambda: drawn(fence(3)),
    "fence-half": lambda: drawn(fence(1.5)),
    "fence-broken": lambda: drawn(fence(3, broken=True)),
    "fence-post": lambda: drawn(post(0.085, 1.05)),
    "gate": lambda: drawn(gate()),
    "iron-fence": lambda: take("night", "fence_seperate", 0.75).grounded(True),
    "iron-fence-broken": lambda: take("night", "fence_seperate_broken", 0.75).grounded(True),
    "pillar": lambda: take("night", "fence_pillar", 0.75).grounded(True),
    "arch": lambda: take("night", "arch", 0.75).grounded(True),
    "bridge": lambda: drawn(bridge(6)),
    "bridge-long": lambda: drawn(bridge(12, 2.4, 0.8)),
    # A camp and a park.
    "tent": lambda: drawn(tent()),
    "bedroll": lambda: drawn(bedroll()),
    "campfire": lambda: drawn(campfire()),
    "sign": lambda: drawn(sign()),
    "signpost": lambda: drawn(signpost()),
    "well": lambda: drawn(well()),
    "bench": lambda: take("park", "bench", 0.72, rock="iron").grounded(True).moved(turn=180),
    "picnic-table": lambda: take("play", "picnic_table", 0.85).grounded(True),
    "lamp": lambda: take("park", "street_lantern", 0.72, rock="iron").grounded(True),
    "lantern-post": lambda: take("night", "post_lantern", 0.75).moved(turn=180),
    "lantern": lambda: take("night", "lantern_standing", 0.55, rock="iron").grounded(True),
    "fountain": lambda: load(folder["park"] / "fountain.gltf", Runs(8, 4, runs["park"]), drop=("fountain_water",
        "fountain_leaves")).moved(scale=0.9),
    "pumpkin": lambda: take("night", "pumpkin_orange", 0.6, bark_dark="moss").grounded(True),
    "pumpkin-face": lambda: take("night", "pumpkin_orange_jackolantern", 0.6, bark_dark="moss", iron="glow").grounded(True).moved(turn=180),
}


# --- Prefabs -------------------------------------------------------------------------------------------------------


def numbers(*values):
    return "[" + ", ".join(f"{v:.2f}".rstrip("0").rstrip(".").replace("-0", "-0") for v in values) + "]"


def box(thing, low=0.0, high=None, inset=0.0):
    a, b = thing.bounds()
    high = b[1] if high is None else high
    size = (b[0] - a[0] - inset, high - low, b[2] - a[2] - inset)
    middle = ((a[0] + b[0]) / 2, (low + high) / 2, (a[2] + b[2]) / 2)
    return f"collider = {{ shape.box.size = {numbers(*size)}, offset = {numbers(*middle)} }}"


def trunk_of(thing, colors=("bark", "bark-dark")):
    """A cylinder around the trunk, up to the crown."""
    near = [c[0] for c in thing.corners if c[2] in colors and c[0][1] < 1.3]
    x, z = (sum(p[k] for p in near) / len(near) for k in (0, 2))
    above = [c[0] for c in thing.corners if c[2] in colors and 0.25 < c[0][1] < 1.9] or near
    radius = sorted(math.hypot(p[0] - x, p[2] - z) for p in above)[len(above) // 2]
    leaves = [c[0][1] for c in thing.corners if c[2] not in colors]
    high = max(1.6, min(min(leaves) + 0.4 if leaves else 3.0, 4.0))
    return cylinder(radius, high, x, z)


def cylinder(radius, high, x=0.0, z=0.0, low=0.0):
    return (f"collider = {{ shape.cylinder = {{ radius = {radius:.2f}, height = {high:.2f} }}, "
        f"offset = {numbers(x, low + high / 2, z)} }}")


def hull(thing, below=99.0, count=14):
    """The smallest shape around a stone, with a few points."""
    points = [c[0] for c in thing.corners if c[0][1] <= below]
    ways = [(math.sin(a) * math.cos(b), math.sin(b), math.cos(a) * math.cos(b))
        for b in (-1.2, -0.45, 0.35, 0.9) for a in (math.tau * k / 6 + b for k in range(6))] + [(0, 1, 0)]
    kept = []
    for way in ways:
        far = tuple(round(v, 2) for v in max(points, key=lambda p: pack.dot(p, way)))
        if far not in kept:
            kept.append(far)
    return "collider.shape.hull.points = [" + ", ".join(numbers(*p) for p in kept) + "]"


def pieces(parts):
    return "[collider.shape.compound]\nparts = [\n" + "".join(f"    {part},\n" for part in parts) + "]"


def block(size, at, turn=None):
    end = f", rotation = {numbers(*turn)}" if turn else ""
    return f"{{ shape.box.size = {numbers(*size)}, offset = {numbers(*at)}{end} }}"


def arch(long, wide, rise):
    """What carries somebody over a bridge: slabs along the arch, and a rail at each side."""
    parts, n = [], 6

    def high(z):
        return rise * (1 - (2 * z / long) ** 2) + 0.09

    for i in range(n):
        a, b = long * (i / n - 0.5), long * ((i + 1) / n - 0.5)
        for x, y, low, top in ((0, wide / 2, -0.3, 0), (-wide / 2 + 0.06, 0.06, 0, 1.0), (wide / 2 - 0.06, 0.06, 0, 1.0)):
            corners = [(x + side * y, high(z) + v, z) for side in (-1, 1) for z in (a, b) for v in (low, top)]
            parts.append("{ shape.hull.points = [" + ", ".join(numbers(*p) for p in corners) + "] }")
    return pieces(parts)


def prefabs():
    """The text of each prefab: what it says about itself, and what it has beside its model."""
    all = {}

    def put(name, about, *lines, model=True):
        head = [f"# {about}", "spawned = true"] + ([f'mesh.model.file = "models/nature/{name}.glb"'] if model else [])
        all[name] = "\n".join(head + [line for line in lines if line]) + "\n"

    def made(name):
        return THINGS[name]()

    kinds = {"oak": "An oak", "beech": "A beech", "poplar": "A poplar", "acacia": "An acacia with flat crowns",
        "pine": "A pine", "dead-tree": "A tree without leaves"}
    for kind, text in kinds.items():
        for size in ("-small", "", "-big"):
            name = kind + size
            if name in THINGS:
                thing = made(name)
                high = thing.bounds()[1][1]
                about = f"{text}, {high:.1f} metres high. Only its trunk is solid."
                sway = 0.03 if kind == "dead-tree" else 0.012 * high + 0.02
                put(name, about, f"sway = {{ amount = {sway:.2f} }}", "fades = { crown = true }", 'surface = "wood"', trunk_of(thing))
    for name, text in {"bush-small": "A small round bush", "bush": "A bush", "bush-big": "A wide bush",
            "bush-flat": "A low bush", "bush-berries": "A bush with red berries"}.items():
        put(name, f"{text}. Not solid: people walk through it.", "sway = { amount = 0.03 }")
    for name, text in {"fern": "A fern", "tall-grass": "A tuft of tall grass", "reeds": "Reeds, for the edge of water",
            "daisies": "White daisies", "sunflowers": "Yellow flowers", "tulips": "Tulips in red, yellow and pink",
            "bluebells": "Blue and violet bellflowers"}.items():
        put(name, f"{text}. For many of them write a `scatter` with the model.", "sway = { amount = 0.05, speed = 1.3 }")
    put("lily-pads", "Leaves and a flower on water. Its origin is at the surface of the water.")
    put("mushroom", "A red mushroom with white dots.")
    put("mushrooms", "Four brown mushrooms.")
    put("mushroom-giant", "A mushroom as high as a tree, whose cap carries somebody.", 'surface = "leaves"', pieces([
        "{ shape.cylinder = { radius = 0.3, height = 1.9 }, offset = [0, 0.95, 0] }",
        "{ shape.cylinder = { radius = 1.25, height = 0.65 }, offset = [0, 2.25, 0] }",
        "{ shape.cylinder = { radius = 0.75, height = 0.35 }, offset = [0, 2.7, 0] }"]))
    for name, text in {"hedge": "A hedge, 1.5 metres long and 1.1 high", "hedge-long": "A hedge, 3 metres long and 1.1 high"}.items():
        put(name, f"{text}, along X.", 'surface = "leaves"', box(made(name), inset=0.1))
    put("hedge-corner", "Where two hedges meet. Its origin is in the corner, and its arms go to +X and to +Z.", 'surface = "leaves"', "solid = {}")
    for name, text in {"stone": "A stone, as high as a knee", "rock": "A rock, 1.5 metres high", "rock-tall": "A rock, 1.7 metres high",
            "boulder": "A boulder, 2.9 metres high", "boulder-big": "A boulder as large as a hut"}.items():
        put(name, f"{text}.", 'surface = "stone"', hull(made(name)))
    for name, text in {"crag": "A crag of dark stone with steps", "crag-tall": "A narrow crag, 4.8 metres high",
            "crag-wide": "A wide crag, 3.5 metres high"}.items():
        put(name, f"{text}. Its steps can be climbed.", 'surface = "stone"', "solid = {}")
    put("log", "A log with moss, 2.6 metres long, along X.", 'surface = "wood"',
        "collider = { shape.capsule = { radius = 0.25, height = 2.6 }, offset = [0, 0.26, 0], rotation = [0, 0, 90] }")
    put("log-seat", "A log to sit on, 1.6 metres long, along X.", 'surface = "wood"',
        "collider = { shape.capsule = { radius = 0.2, height = 1.6 }, offset = [0, 0.21, 0], rotation = [0, 0, 90] }")
    put("stump", "What is left of a tree. Somebody can sit on it.", 'surface = "wood"', cylinder(0.36, 0.42))
    put("stump-big", "What is left of a large tree. As high as a table.", 'surface = "wood"', cylinder(0.66, 0.55))
    put("wood-pile", "Six logs for the fire.", 'surface = "wood"', box(made("wood-pile")))
    for k in range(1, 5):
        put(f"path-{k}", f"Stones of a path, 1.5 metres long{', with gaps' if k > 2 else ''}. Lay the four of them in turn.", 'surface = "stone"')
    post = "On the left it has a post, so that the next one goes on where it ends. The last needs a `nature/fence-post`."
    put("fence", f"A wooden fence, 3 metres long, along X. {post}", 'surface = "wood"',
        "collider = { shape.box.size = [3, 1.1, 0.16], offset = [0, 0.55, 0.03] }")
    put("fence-half", f"A wooden fence, 1.5 metres long, along X. {post}", 'surface = "wood"',
        "collider = { shape.box.size = [1.5, 1.1, 0.16], offset = [0, 0.55, 0.03] }")
    put("fence-broken", "A fence with a broken rail, 3 metres long, along X. Somebody can climb over it on the right.",
        'surface = "wood"', pieces([block((1.6, 1.0, 0.16), (-0.7, 0.5, 0.03)), block((1.4, 0.5, 0.16), (0.8, 0.25, 0.03))]))
    put("fence-post", "The last post of a wooden fence.", 'surface = "wood"', cylinder(0.09, 1.05))
    put("gate", "The leaf of a gate for a wooden fence, 1.4 metres wide. It turns around its origin, on its left: with "
        "`level/doors`\n# write `opens = { by = \"hand\" }` beside it.", 'surface = "wood"',
        "collider = { shape.box.size = [1.36, 0.95, 0.12], offset = [0.7, 0.53, 0] }")
    put("iron-fence", "An iron fence with points, 3 metres long and 1.5 high, along X.", 'surface = "metal"',
        "collider = { shape.box.size = [3, 1.5, 0.12], offset = [0, 0.75, 0] }")
    put("iron-fence-broken", "An iron fence with a gap in its middle, 3 metres long, along X.", 'surface = "metal"',
        pieces([block((1.15, 1.5, 0.12), (-0.92, 0.75, 0)), block((0.85, 1.5, 0.12), (1.07, 0.75, 0))]))
    put("pillar", "A stone pillar between two fences, 1.7 metres high.", 'surface = "stone"',
        "collider = { shape.box.size = [0.38, 1.65, 0.38], offset = [0, 0.83, 0] }")
    put("arch", "An arch of stone over a way, 2.3 metres wide inside.", 'surface = "stone"', pieces([
        block((0.44, 2.0, 0.5), (-1.34, 1.0, 0)), block((0.44, 2.0, 0.5), (1.34, 1.0, 0)),
        block((1.3, 0.4, 0.45), (-0.95, 2.45, 0), (0, 0, 50)), block((1.3, 0.4, 0.45), (0.95, 2.45, 0), (0, 0, -50)),
        block((1.0, 0.45, 0.5), (0, 2.95, 0))]))
    put("bridge", "A wooden bridge over 6 metres, along Z, 2 metres wide inside and 0.5 higher in its middle. Its ends lie on the banks.",
        'surface = "wood"', arch(6, 2.2, 0.45))
    put("bridge-long", "A wooden bridge over 12 metres, along Z, 2.2 metres wide inside and 0.9 higher in its middle.",
        'surface = "wood"', arch(12, 2.4, 0.8))
    put("tent", "A tent for two, open at its front, -Z.", 'surface = "carpet"', "solid = {}")
    put("bedroll", "A blanket and a pillow. The head is at -Z.", 'surface = "carpet"')
    put("campfire", "A fire between stones. `parts.fire.emitter.on = false` puts out the flames, and `parts.fire.light.energy = 0` its light.",
        'surface = "stone"', cylinder(0.55, 0.3), "", "[parts.fire]", "at = [0, 0.14, 0]",
        'emitter = { effect = "fire", scale = 0.75 }', 'light = { color = "#ff9a40", energy = 3.5, range = 11, shadow = true }')
    put("sign", "A board on a post. It looks to -Z. Words on it: a part with `text3` or `label` in front of it.", 'surface = "wood"',
        "collider = { shape.box.size = [0.3, 1.5, 0.2], offset = [0, 0.75, 0] }")
    put("signpost", "Three boards that point somewhere: to the right, to the left and back.", 'surface = "wood"', cylinder(0.1, 2.2))
    put("well", "A well with a roof and a bucket.", 'surface = "stone"', pieces([
        "{ shape.cylinder = { radius = 0.98, height = 0.86 }, offset = [0, 0.43, 0] }",
        block((0.16, 2.0, 0.16), (-0.92, 1.0, 0)), block((0.16, 2.0, 0.16), (0.92, 1.0, 0)), block((2.5, 0.7, 1.7), (0, 2.3, 0))]))
    put("bench", "A bench for two. It looks to -Z.", 'surface = "wood"', pieces([
        block((1.44, 0.45, 0.6), (0, 0.23, -0.08)), block((1.44, 0.6, 0.18), (0, 0.72, 0.3))]))
    put("picnic-table", "A table with two benches.", 'surface = "wood"', pieces([
        block((1.7, 0.85, 0.8), (0, 0.43, 0)), block((1.7, 0.48, 1.7), (0, 0.24, 0))]))
    lamp = 'light = {{ color = "#ffcf8a", energy = {energy}, range = {range} }}'
    put("lamp", "A street lamp, 3.2 metres high.", 'surface = "metal"', cylinder(0.14, 3.0), "", "[parts.bulb]",
        "at = [0, 2.62, 0]", lamp.format(energy=1.8, range=10))
    put("lantern-post", "A lantern that hangs from a post, 2.5 metres high.", 'surface = "wood"',
        "collider = { shape.box.size = [0.26, 2.45, 0.26], offset = [0, 1.22, 0] }", "", "[parts.bulb]", "at = [0, 1.52, -0.75]",
        lamp.format(energy=1.4, range=9))
    put("lantern", "A lantern on the ground. In a hand: `attached = { bone = \"handslot.r\" }`.", 'surface = "metal"', "", "[parts.bulb]",
        "at = [0, 0.24, 0]", lamp.format(energy=1.6, range=6))
    put("fountain", "A fountain with water, 3.6 metres wide.", 'surface = "stone"', pieces([
        "{ shape.cylinder = { radius = 1.72, height = 0.5 }, offset = [0, 0.25, 0] }",
        "{ shape.cylinder = { radius = 0.25, height = 1.4 }, offset = [0, 0.7, 0] }"]), "", "[parts.water]",
        "at = [0, 0.36, 0]", 'water = { size = [2.9, 2.9], round = true, color = "#2f8fae", shallow = "#7fd6e2", clear = 0.6, foam = 0.06 }')
    put("pumpkin", "A pumpkin.", cylinder(0.28, 0.38))
    put("pumpkin-face", "A pumpkin with a face that shines. It looks to -Z.", cylinder(0.42, 0.7), "", "[parts.candle]", "at = [0, 0.4, -0.55]",
        'light = { color = "#ff9d3c", energy = 1.4, range = 4 }')
    for name, text in forests().items():
        all[name] = text
    return all


GRASS = {    # Of each season: its shade, tips, how dry, flowers.
    "": ("#4f8a35", "#9ccb52", 0.2, ["#f7f3e8", "#f2c14e", "#d96c8a", "#8a7fd6"]),
    "-autumn": ("#7d7433", "#c9b04f", 0.6, ["#f7f3e8", "#e8a23c"]),
    "-winter": ("#aebcb9", "#eef4f5", 0.0, []),
    "-spring": ("#559a38", "#abd95a", 0.05, ["#ffffff", "#ffd84f", "#ff9dbb", "#9fa4f0"]),
}


def forests():
    """Whole forests: a part for each kind of growth, for every terrain or plane that it is a part of."""
    all = {}

    def models(names):
        return "[" + ", ".join(f'"models/nature/{name}.glb"' for name in names) + "]"

    def put(name, about, parts, season="", grass=0.3, density=45):
        look = f'look.texture = "textures/nature/{season[1:]}.webp"' if season else ""
        lines = [f"# {about}", "# Make it a part of the ground: `parts.forest.prefab = \"nature/" + name + season + "\"`.",
            "spawned = true", ""]
        for part, numbers in parts.items():
            lines += [f"[parts.{part}]"] + ([look] if look else []) + [f"scatter = {numbers}", ""]
        if grass:
            shade, tips, dry, flowers = GRASS[season]
            colors = ", ".join(f'"{color}"' for color in flowers)
            flowers_each = (2.5 if season == "-spring" else 1.2) * (1 if name == "meadow" else 0.4)
            bloom = f", flowers = {flowers_each:.1f}, flower_colors = [{colors}]" if flowers else ""
            lines += ["[parts.grass]", f'grass = {{ height = {grass}, width = 0.045, density = {density}, color = "{shade}", '
                f'tips = "{tips}", dry = {dry}{bloom}, limits = {{ clumps = 0.55, clump_width = 14 }}, distance = 60 }}', ""]
        all[name + season] = "\n".join(lines).rstrip() + "\n"

    def low(names, density, extra="", seed=1, sway=0.5):
        return (f"{{ models = {models(names)}, density = {density}, spacing = 0.7, solid = false, sway = {sway}, seed = {seed}, "
            f"distance = 70{extra} }}")

    near = ", limits = { clumps = 0.6, clump_width = 11, paths = 0.4 }"
    stones = (f"{{ models = {models(['rock', 'rock-tall', 'boulder'])}, density = 0.12, spacing = 7, size = [0.5, 1.1], sink = 0.15, "
        "limits = { slope = [0, 60] }, seed = 5 }")
    dead = (f"{{ models = {models(['log', 'stump', 'stump-big'])}, density = 0.12, spacing = 6, size = [0.85, 1.15], sink = 0.04, "
        "lean = 1, limits = { slope = [0, 20] }, seed = 6 }")
    for season, text in {"": "in summer", "-autumn": "in autumn", "-winter": "in the snow", "-spring": "in spring, when it blooms"}.items():
        still = season == "-winter"
        put("forest", f"A forest of oaks, beeches and poplars {text}, with all that grows below them.", {
            "trees": f"{{ models = {models(['oak-small', 'oak', 'oak-big', 'beech-small', 'beech', 'beech', 'poplar-small', 'poplar'])}, "
                "density = 3.4, spacing = 3.9, size = [0.85, 1.2], sink = 0.05, sway = 0.6, limits = { paths = 2 } }",
            "bushes": low(["bush-small", "bush", "bush-big", "bush-flat"] + ([] if still else ["bush-berries"]), 2.5, near, 2),
            "plants": low(["fern", "tall-grass"] if still else ["fern", "fern", "tall-grass", "mushroom", "mushrooms"], 9, near, 3),
            "stones": stones, "dead-wood": dead}, season)
        put("pines", f"A forest of pines {text}, with ferns, mushrooms and rocks.", {
            "trees": f"{{ models = {models(['pine-small', 'pine', 'pine', 'pine-big', 'pine-big'])}, density = 3.2, spacing = 3.8, "
                "size = [0.8, 1.2], sink = 0.05, sway = 0.5, limits = { paths = 2 } }",
            "bushes": low(["bush-small", "bush-flat"] + ([] if still else ["bush-berries"]), 0.7, near, 2),
            "plants": low(["fern", "tall-grass"] if still else ["fern", "mushroom", "mushrooms"], 6, near, 3),
            "stones": stones, "dead-wood": dead}, season, density=25)
        put("meadow", f"Open land {text}, with a few trees, bushes and flowers in groups.", {
            "trees": f"{{ models = {models(['oak-small', 'oak', 'oak-big', 'beech'])}, density = 0.35, spacing = 6, size = [0.9, 1.25], "
                "sink = 0.05, sway = 0.6, limits = { paths = 2.5, clumps = 0.5, clump_width = 40 }, seed = 4 }",
            "bushes": low(["bush-small", "bush", "bush-flat"], 0.4, near, 2),
            **({} if still else {"flowers": low(["daisies", "sunflowers", "tulips", "bluebells"], 9,
                ", limits = { clumps = 0.8, clump_width = 16, paths = 0.3 }", 3, 0.8)}),
            "stones": stones}, season, 0.34, 70)
    put("savanna", "Dry land with acacias and yellow grass.", {
        "trees": f"{{ models = {models(['acacia-small', 'acacia', 'acacia-big'])}, density = 0.5, spacing = 8, size = [0.85, 1.2], "
            "sink = 0.05, sway = 0.5, limits = { paths = 2, clumps = 0.4 } }",
        "bushes": low(["bush-flat", "tall-grass", "tall-grass"], 2.5, near, 2), "stones": stones}, "-autumn", 0.4, 60)
    all["savanna"] = all.pop("savanna-autumn").replace("-autumn", "")
    put("dead-forest", "Bare trees and dark crags, for a place that nobody likes.", {
        "trees": f"{{ models = {models(['dead-tree-small', 'dead-tree', 'dead-tree-big'])}, density = 2.2, spacing = 3.5, "
            "size = [0.85, 1.25], sink = 0.05, sway = 0.2, limits = { paths = 1.5 } }",
        "crags": f"{{ models = {models(['crag', 'crag-tall', 'crag-wide'])}, density = 0.12, spacing = 11, size = [0.6, 1.0], sink = 0.2, seed = 3 }}",
        "plants": low(["fern", "tall-grass", "mushrooms"], 1.5, near, 2), "stones": stones, "dead-wood": dead}, "-autumn", 0)
    all["dead-forest"] = all.pop("dead-forest-autumn").replace("-autumn", "")
    return all


def catalogue(piece, folder, things, wide=30.0, gap=0.7, light="light-day", ground="#7fa65a", more=""):
    """A scene with every thing once, in rows that begin with the lowest, beside a person of 1.8 m."""
    sizes = {name: thing().bounds() if callable(thing) else thing.bounds() for name, thing in things.items()}
    lines = ["# Every thing once, beside a person of 1.8 metres.", "[entities.sky]", f'prefab = "{light}"', "", "[entities.ground]",
        "at = [0, 0, 0]", "mesh.plane.size = [160, 160]", f'material = {{ color = "{ground}", roughness = 1 }}', "solid = {}", "",
        "[entities.person]", "at = [-1.5, 0, 0]", 'animator = { model = "dummy.glb", graph = "adventurer" }', "turns = {}", ""]
    x = z = deep = 0.0
    far = 0.0
    for name in sorted(things, key=lambda name: round(sizes[name][1][1], 1)):
        low, high = sizes[name]
        w, d = high[0] - low[0], high[2] - low[2]
        if x + w > wide:
            x, z, deep = 0.0, z - deep - 1.0, 0.0
        lines += [f"[entities.{name}]", f'prefab = "{folder}/{name}"',
            f"at = [{x - low[0]:.2f}, {max(0.0, -low[1]) if low[1] < -0.05 else 0:g}, {z - high[2]:.2f}]"]
        x, deep, far = x + w + gap, max(deep, d), z - deep - d
    lines += ["", "[entities.eye]", f"at = [{wide / 2:g}, 11, 13]", "transform.rotation = [-32, 0, 0]", "camera = { fov = 70 }", more]
    (piece / "demo/parts.toml").write_text("\n".join(lines).rstrip() + "\n")


if __name__ == "__main__":
    catalogue(PIECE, "nature", THINGS)
    for old in PIECE.glob("assets/prefabs/nature/*.toml"):
        old.unlink()
    for name, text in prefabs().items():
        file = PIECE / f"assets/prefabs/nature/{name}.toml"
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)
    pack.ship(PIECE, "nature", THINGS, Palette(COLORS), SEASONS, WANTED)
