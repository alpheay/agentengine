"""Makes the models and pictures of `level/track`. See `level/nature/art/pack.py` for what it needs.

    python3 make.py RAW [NAME ..]     RAW holds the folders of the packs as they were downloaded

The road is drawn here: `src/track.rs` lays its pieces together and has the same lines, so both have to change together.
A piece begins at the origin and goes to the front, -Z. What stands beside the road comes from three packs.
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
    "asphalt": ("#8a8f9c", "#6a6f7e", "#4d5262"),
    "verge": ("#a6a7ab", "#83858d", "#5f626d"),
    "line": ("#ffffff", "#f3f4f4", "#cfd5da"),
    "kerb": ("#ff6a58", "#e0443f", "#a92c3b"),
    "kerb-light": ("#ffffff", "#f1f2f3", "#c3cad2"),
    "rail": ("#ff6a58", "#e0443f", "#a5293a"),
    "rail-light": ("#ffffff", "#eef1f3", "#b4bec8"),
    "deck": ("#cfccc7", "#a5a2a4", "#6f6c78"),
    "deck-dark": ("#8d8a90", "#6b6873", "#45434f"),
    "steel": ("#dfe5ea", "#a7b2bd", "#66717f"),
    "steel-dark": ("#8c97a3", "#626d7a", "#3f4855"),
    "black": ("#565c69", "#333844", "#1e212b"),
    "white": ("#ffffff", "#f1f4f6", "#c4cfd8"),
    "red": ("#ff7a66", "#e84c44", "#b22c3f"),
    "blue": ("#66c1f3", "#3897dc", "#2a6cb5"),
    "yellow": ("#ffe06a", "#fcbc36", "#e08a28"),
    "green": ("#9adf6c", "#56b752", "#2f8a4d"),
    "orange": ("#ffad5a", "#f77f2f", "#cc5426"),
    "glass": ("#c9eef7", "#7fc6e2", "#4b8fba"),
    "wood": ("#dca46c", "#b5784c", "#7f4e37"),
    "card": ("#e9bd85", "#cb935a", "#97633f"),
    "seat": ("#5db4ec", "#3a8ed6", "#2a62a8"),
    "skin": ("#ffd9b8", "#f2b48d", "#c97f5f"),
    "skin-dark": ("#b98058", "#96603f", "#6b412d"),
}
KINDS = {
    "asphalt": {},
    "dirt": {
        "asphalt": ("#c99a68", "#a97a4f", "#7f583d"), "verge": ("#b98d5f", "#8f6a45", "#664934"),
        "line": ("#b88a5b", "#9c7248", "#7f583d"), "deck": ("#cda274", "#a37850", "#6d4d3a"),
        "deck-dark": ("#8c6446", "#694936", "#45302a"), "kerb": ("#e8d2a6", "#cfae7c", "#9b7a57"),
        "kerb-light": ("#b1875d", "#8f6a48", "#664934"), "rail": ("#dca46c", "#b5784c", "#7f4e37"),
        "rail-light": ("#b98a5c", "#93633f", "#653f2e"),
    },
    "ice": {
        "asphalt": ("#e6f5fd", "#b7dcf0", "#7fb1d3"), "verge": ("#ffffff", "#e6f0f8", "#b3cadd"),
        "line": ("#7cc4ee", "#5aa8dc", "#3f83bd"), "deck": ("#d7e8f4", "#a3c0d8", "#6b88a8"),
        "deck-dark": ("#89a5c0", "#647f9d", "#435a78"), "kerb": ("#6cc2f2", "#3c97da", "#2b68ae"),
        "rail": ("#6cc2f2", "#3c97da", "#2b68ae"),
    },
    "toy": {
        "asphalt": ("#ffb163", "#fb8a36", "#d5602a"), "verge": ("#ffa24f", "#f1772a", "#c24f24"),
        "line": ("#ffd9a8", "#ffc078", "#f29a4c"), "deck": ("#f8953f", "#dc6a28", "#a24522"),
        "deck-dark": ("#c4602a", "#9c4524", "#6d2f20"), "kerb": ("#5ab4f0", "#3288d8", "#285dab"),
        "rail": ("#5ab4f0", "#3288d8", "#285dab"), "rail-light": ("#ffd75e", "#f9b332", "#da8328"),
    },
}

DL = RAW / "worlds/dl"
HALF = 5.6          # Half of a road with what is beside it.
TOP = 0.08          # Of the road over the ground, so that a wide plane below it does not flicker.
RISE = 6.0          # From one level to the next.


# --- The lines of the pieces, the same ones as in track.rs -----------------------------------------------------------


def soft(t):
    return t * t * (3 - 2 * t)


def soft_slope(t):
    return 6 * t * (1 - t)


def straight(long, count):
    return [((0, 0, -long * i / count), 0.0) for i in range(count + 1)]


def curve(radius, count):
    """A quarter of a circle to the left. Its angle is how far it has turned, in radians."""
    turn = [math.pi / 2 * i / count for i in range(count + 1)]
    return [((-radius * (1 - math.cos(a)), 0, -radius * math.sin(a)), a) for a in turn]


def swerve(side, count):
    """40 m to the front and 10 m to a side, -1 for the left one."""
    return [((side * 10 * soft(i / count), 0, -40 * i / count), -side * math.atan(10 * soft_slope(i / count) / 40))
        for i in range(count + 1)]


def up(count):
    return [((0, RISE * soft(i / count), -40 * i / count), 0.0) for i in range(count + 1)]


def bump(count):
    return [((0, 1.2 * math.sin(math.pi * i / count) ** 2, -20 * i / count), 0.0) for i in range(count + 1)]


LINES = {
    "short": straight(10, 1), "straight": straight(20, 2), "tight": curve(10, 10), "left": curve(20, 14), "wide": curve(40, 24),
    "swerve-left": swerve(-1, 20), "swerve-right": swerve(1, 20), "up": up(18), "bump": bump(14),
}


def beside(point, out, high):
    """So far to the right of a point of a line, and so high over it."""
    (x, y, z), a = point
    return x + out * math.cos(a), y + high, z - out * math.sin(a)


def ribbon(thing, line, low, high, color, light=(0.5, 0.5), skip=None):
    """A strip along a line between two places of (how far to the right, how high), the left one first."""
    for i, (a, b) in enumerate(zip(line, line[1:])):
        name = color(i) if callable(color) else color
        if name is None:
            continue
        four = [beside(a, *low), beside(a, *high), beside(b, *high), beside(b, *low)]
        lights = (light[0], light[1], light[1], light[0])
        u, v = pack.minus(four[1], four[0]), pack.minus(four[3], four[0])
        n = pack.unit(pack.cross(u, v))
        corners = [(p, n, name, k) for p, k in zip(four, lights)]
        thing.corners += [corners[0], corners[1], corners[2], corners[0], corners[2], corners[3]]
    return thing


def finer(line):
    """The same line with a point between each two, for kerbs."""
    out = [line[0]]
    for a, b in zip(line, line[1:]):
        out += [(tuple((p + q) / 2 for p, q in zip(a[0], b[0])), (a[1] + b[1]) / 2), b]
    return out


def road(name):
    line, thing = LINES[name], Thing()
    is_curve = name in ("tight", "left", "wide") or name.startswith("swerve")
    for side in (-1, 1):
        def strip(a, b, color, light):
            (oa, ha), (ob, hb) = a, b
            low, high, lights = ((oa, ha), (ob, hb), light) if side > 0 else ((-ob, hb), (-oa, ha), light[::-1])
            ribbon(thing, line, low, high, color, lights)
        # The tyres have made the middle of each side darker.
        strip((0, TOP), (1.0, TOP), "asphalt", (0.62, 0.52))
        strip((1.0, TOP), (2.4, TOP), "asphalt", (0.52, 0.36))
        strip((2.4, TOP), (3.6, TOP), "asphalt", (0.36, 0.52))
        strip((3.6, TOP), (4.3, TOP), "asphalt", (0.52, 0.6))
        strip((4.3, TOP), (4.55, TOP), "line", (0.8, 0.8))
        if is_curve:
            strip((4.55, TOP), (4.6, TOP + 0.05), lambda i: ("kerb", "kerb-light")[i % 2], (0.4, 0.7))
            strip((4.6, TOP + 0.05), (5.45, TOP + 0.03), lambda i: ("kerb", "kerb-light")[i % 2], (0.7, 0.55))
            strip((5.45, TOP + 0.03), (HALF, -0.1), "verge", (0.5, 0.1))
        else:
            strip((4.55, TOP), (5.45, TOP), "verge", (0.6, 0.45))
            strip((5.45, TOP), (HALF, -0.1), "verge", (0.45, 0.1))
    return thing


def deck(name):
    """What holds a road in the air."""
    line, thing = LINES[name], Thing()
    ribbon(thing, line, (HALF + 0.05, 0.06), (HALF + 0.05, -0.55), "deck", (0.95, 0.5))
    ribbon(thing, line, (-HALF - 0.05, -0.55), (-HALF - 0.05, 0.06), "deck", (0.5, 0.95))
    ribbon(thing, line, (5.3, 0.06), (HALF + 0.05, 0.06), "deck", (1, 1))
    ribbon(thing, line, (-HALF - 0.05, 0.06), (-5.3, 0.06), "deck", (1, 1))
    ribbon(thing, line, (HALF + 0.05, -0.55), (4.2, -1.0), "deck-dark", (0.8, 0.5))
    ribbon(thing, line, (-4.2, -1.0), (-HALF - 0.05, -0.55), "deck-dark", (0.5, 0.8))
    return ribbon(thing, line, (4.2, -1.0), (-4.2, -1.0), "deck-dark", (0.45, 0.45))


def bank():
    """The walls below a road that rises, down to the ground."""
    thing, line = Thing(), LINES["up"]
    for side in (-1, 1):
        for a, b in zip(line, line[1:]):
            out = side * (HALF + 0.05)
            high = [beside(a, out, 0.06), beside(b, out, 0.06)]
            low = [(p[0], -0.1, p[2]) for p in high]
            four = [high[0], low[0], low[1], high[1]] if side > 0 else [high[1], low[1], low[0], high[0]]
            corners = [(p, (side, 0, 0), "deck", 0.25 + 0.7 * max(0, p[1]) / RISE) for p in four]
            # Seen from the outside against the clock.
            corners = corners[::-1]
            thing.corners += [corners[0], corners[1], corners[2], corners[0], corners[2], corners[3]]
        low, high = ((5.3, 0.06), (HALF + 0.05, 0.06)) if side > 0 else ((-HALF - 0.05, 0.06), (-5.3, 0.06))
        ribbon(thing, line, low, high, "deck", (1, 1))
    w = HALF + 0.05
    end = [(w, RISE + 0.06, -40), (w, -0.1, -40), (-w, -0.1, -40), (-w, RISE + 0.06, -40)]
    corners = [(p, (0, 0, -1), "deck", 0.25 + 0.7 * max(0, p[1]) / RISE) for p in end]
    thing.corners += [corners[0], corners[1], corners[2], corners[0], corners[2], corners[3]]
    return thing


def rail(name, out):
    """A barrier along a road, in blocks of red and white. It looks the same from both sides."""
    line, thing = finer(LINES[name]) if name in ("short", "straight") else LINES[name], Thing()
    if name in ("short", "straight"):
        line = finer(line)

    def color(i):
        return ("rail", "rail-light")[i % 2]
    profile = [(0.26, 0.0), (0.24, 0.22), (0.13, 0.4), (0.12, 0.86), (-0.12, 0.86), (-0.13, 0.4), (-0.24, 0.22), (-0.26, 0.0)]
    for (d1, h1), (d2, h2) in zip(profile, profile[1:]):
        ribbon(thing, line, (out + d2, h2), (out + d1, h1), color, (0.15 + 0.85 * h2, 0.15 + 0.85 * h1))
    for place, way in ((line[0], 1), (line[-1], -1)):
        ends = [(beside(place, out + d, h), h) for d, h in profile]
        n = (math.sin(place[1]) * way, 0, math.cos(place[1]) * way)
        for i in range(1, len(ends) - 1):
            three = [ends[0], ends[i], ends[i + 1]]
            three = three if way > 0 else three[::-1]
            thing.corners += [(p, n, color(0 if way > 0 else len(line) - 2), 0.15 + 0.85 * h) for p, h in three]
    return thing


def start():
    """The line where a lap begins, in squares, thin over the road."""
    shape = Shape()
    for i in range(11):
        for k in range(2):
            x, z = -4.3 + 8.6 / 11 * i, -0.78 * k
            shape.face([(x, 0, z - 0.78), (x, 0, z), (x + 8.6 / 11, 0, z), (x + 8.6 / 11, 0, z - 0.78)],
                "white" if (i + k) % 2 else "black")
    thing = drawn(shape)
    thing.corners = [(p, (0, 1, 0), c, 0.7) for p, _, c, _ in thing.corners]
    return thing


def grid():
    """Places for four cars behind the line, on 20 m of road: each has a line in front of it."""
    shape = Shape()

    def bar(x, z, wide, deep):
        shape.face([(x - wide / 2, 0, z - deep / 2), (x - wide / 2, 0, z + deep / 2), (x + wide / 2, 0, z + deep / 2),
            (x + wide / 2, 0, z - deep / 2)], "white")
    for i in range(4):
        x, z = 2.3 if i % 2 == 0 else -2.3, -20 + 3.6 + 5 * i
        bar(x, z, 2.7, 0.22), bar(x - 1.24, z + 0.75, 0.22, 1.3), bar(x + 1.24, z + 0.75, 0.22, 1.3)
    thing = drawn(shape)
    thing.corners = [(p, (0, 1, 0), c, 0.7) for p, _, c, _ in thing.corners]
    return thing


def kicker():
    """A ramp on the road that lets a car fly, 8 m wide and 1.5 m high."""
    count, w = 8, 4.0
    line = [((0, TOP + 1.5 * (i / count) ** 1.6, -9 * i / count), 0.0) for i in range(count + 1)]
    thing = Thing()
    for k in range(4):
        ribbon(thing, line, (-w + 2 * k, 0), (-w + 2 * k + 2, 0), lambda i, k=k: ("orange", "yellow")[(i // 2 + k) % 2], (0.6, 0.6))
    for side in (-1, 1):
        for a, b in zip(line, line[1:]):
            four = [(side * w, a[0][1], a[0][2]), (side * w, 0, a[0][2]), (side * w, 0, b[0][2]), (side * w, b[0][1], b[0][2])]
            corners = [(p, (side, 0, 0), "steel-dark", 0.4 + 0.4 * p[1]) for p in (four[::-1] if side > 0 else four)]
            thing.corners += [corners[0], corners[1], corners[2], corners[0], corners[2], corners[3]]
    high = line[-1][0][1]
    end = [(w, high, -9), (w, 0, -9), (-w, 0, -9), (-w, high, -9)]
    corners = [(p, (0, 0, -1), "steel-dark", 0.4 + 0.4 * p[1]) for p in end]
    thing.corners += [corners[0], corners[1], corners[2], corners[0], corners[2], corners[3]]
    return thing


def pillar():
    """1 m high, to be stretched, and a head that is not."""
    return Shape().lathe([(1.15, 0), (0.95, 0.0), (0.95, 1), (0, 1)], ["deck-dark", "deck", "deck"], 10, 30)


def pillar_head():
    return Shape().box((8.4, 0.5, 2.2), "deck", (0, -1.25, 0), 0.12).lathe([(0.95, -2.2), (1.7, -1.5), (0, -1.5)], "deck", 10, 30)


def chevrons(side):
    """A board with arrows to the left, -1, or to the right, for the outside of a curve."""
    shape = Shape().box((5.4, 1.5, 0.16), "white", (0, 1.75, 0), 0)
    for x in (-2, 2):
        shape.box((0.18, 1.1, 0.14), "steel-dark", (x, 0.5, -0.08), 0)
    z = 0.095
    for k in range(4):
        x = -2.2 + 1.3 * k
        for s in (1, -1):
            four = [(-side * px, py, z) for px, py in ((x, 1.75), (x + 0.55, 1.75 + 0.62 * s), (x + 1.05, 1.75 + 0.62 * s), (x + 0.5, 1.75))]
            shape.face(four if s * side > 0 else four[::-1], "red")
    return shape


def tyres():
    """Four stacks of tyres in a row, 2.6 m wide."""
    shape = Shape()
    for k in range(4):
        for i in range(3):
            y = 0.31 * i
            tyre = Shape().lathe([(0.2, 0.0), (0.34, 0.05), (0.34, 0.25), (0.2, 0.3), (0.18, 0.15)],
                "white" if (k + i) % 2 else "black", 8, 50)
            shape.add(tyre, (-0.99 + 0.66 * k, y, 0))
    return shape


def crowd():
    """People on the rows of a stand, looking to -Z. Its rows are 0.644 m deep and 0.583 m high."""
    any_of = random.Random(4)
    people = Thing()
    for row in range(7):
        for seat in range(12):
            if any_of.random() < 0.24:
                continue
            is_up = any_of.random() < 0.25
            high, wide = (0.62 if is_up else 0.4) * any_of.uniform(0.9, 1.1), any_of.uniform(0.2, 0.24)
            shirt = any_of.choice(["red", "blue", "yellow", "green", "orange", "white", "red", "blue"])
            skin, hair = any_of.choice(["skin", "skin", "skin-dark"]), any_of.choice(["black", "wood", "yellow", "card", "black", shirt])
            shape = Shape().lathe([(wide, 0), (wide * 0.75, high), (0, high + 0.05)], shirt, 5, 180)
            if is_up:
                for side in (-1, 1):
                    arm = Shape().lathe([(0.07, 0), (0, 0.5)], shirt, 3, 180)
                    shape.add(arm, (side * wide * 0.8, high * 0.8, 0), (0, 0, -side * any_of.uniform(8, 24)))
            person = drawn(shape)
            person.add(drawn(Shape().lathe([(0.06, 0), (0.21, 0.1), (0.2, 0.22)], skin, 5, 180)), (0, high - 0.02, 0))
            person.add(drawn(Shape().lathe([(0.22, 0.2), (0.17, 0.35), (0, 0.4)], hair, 5, 180)), (0, high - 0.02, 0))
            at = (-4.18 + 0.76 * seat + any_of.uniform(-0.08, 0.08), 3.03 + 0.583 * row, -3.6 + 0.644 * row)
            people.add(person, at, any_of.uniform(-25, 25))
    return people


def checkered():
    """The cloth of this flag has one colour in the pack."""
    flag = racing("flagCheckers", 4.5)
    (x, y, z), (x2, y2, z2) = flag.of(["black"]).bounds()
    cloth, wide, high = Shape(), (x2 - x) / 3, (y2 - y) / 6
    for i in range(3):
        for k in range(6):
            a, b, c, d = x + wide * i, x + wide * (i + 1), y + high * k, y + high * (k + 1)
            color = "black" if (i + k) % 2 else "white"
            cloth.face([(a, c, z2), (b, c, z2), (b, d, z2), (a, d, z2)], color)
            cloth.face([(b, c, z), (a, c, z), (a, d, z), (b, d, z)], color)
    return flag.of(["black"], False).add(drawn(cloth))


# --- Things of the packs ---------------------------------------------------------------------------------------------

FLAT = {"grey": "steel", "red": "red", "road": "steel-dark", "grass": "green", "_defaultMat": "white", "glass": "glass", "pylon": "orange",
    "checkers": "black", "bark": "wood", "white": "white", "wall": "steel", "net": "steel", "tankco": "blue"}
TOY = {(8, 3): "blue", (15, 2): "card", (5, 2): "yellow", (11, 1): "orange", (13, 2): "white", (3, 1): "wood"}


def racing(name, scale, turn=0.0, **names):
    """A thing of the Racing Kit, whose origin is far away from it."""
    thing = load(DL / f"k-racing-kit/Models/glTF format/{name}.gltf", {**FLAT, **names})
    return thing.grounded(True).moved(turn=turn, scale=scale).lit()


def kenney(pack_name, name, scale):
    return load(DL / f"{pack_name}/Models/GLB format/{name}.glb", Runs(16, 4, TOY)).moved(scale=scale)


THINGS = {name: (lambda name=name: road(name)) for name in LINES}
THINGS |= {f"{name}-deck": (lambda name=name: deck(name)) for name in ("short", "straight", "tight", "left", "wide", "swerve-left",
    "swerve-right")}
THINGS |= {
    "up-bank": lambda: bank(),
    # `out` is to the left of the road, and `in` to the right: a piece to the right is the same one from its end.
    "rail": lambda: rail("straight", 0), "rail-short": lambda: rail("short", 0), "rail-up": lambda: rail("up", 0),
    **{f"rail-{name}-{'in' if out < 0 else 'out'}": (lambda name=name, out=out: rail(name, out))
        for name in ("tight", "left", "wide", "swerve-left", "swerve-right") for out in (-5.95, 5.95)},
    "start": lambda: start(), "grid": lambda: grid(), "kicker": lambda: kicker(),
    "pillar": lambda: drawn(pillar()), "pillar-head": lambda: drawn(pillar_head()), "chevrons-left": lambda: drawn(chevrons(-1)),
    "chevrons-right": lambda: drawn(chevrons(1)),
    "tyres": lambda: drawn(tyres()),
    "gate": lambda: racing("overheadRoundColored", 8.2, red="red", road="black"),
    "arch": lambda: racing("overheadRound", 8.2, road="blue"),
    "stand": lambda: racing("grandStand", 10, road="seat"),
    "stand-covered": lambda: racing("grandStandCovered", 10, road="seat"),
    "crowd": lambda: crowd(),
    "tent": lambda: racing("tent", 5), "tent-closed": lambda: racing("tentClosedLong", 5, grass="blue"),
    "flag": lambda: checkered(), "flag-red": lambda: racing("flagRed", 4.5), "flag-green": lambda: racing("flagGreen", 4.5),
    "lights": lambda: racing("lightRedDouble", 5), "pits": lambda: racing("pitsGarage", 7.5, tankco="blue"),
    "fence": lambda: racing("fenceCurved", 5),
    "barrier": lambda: racing("barrierWall", 6),
    "cone": lambda: kenney("k-car-kit", "cone", 1.25), "box": lambda: kenney("k-car-kit", "box", 1.4),
    "item-box": lambda: kenney("k-toy-car-kit", "item-box", 3.0),
}

if __name__ == "__main__":
    pack.ship(PIECE, "track", THINGS, Palette(COLORS), KINDS, WANTED)
