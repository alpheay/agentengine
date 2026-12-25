"""Makes assets/models/base/*.glb and their two pictures out of Kenney's Modular Space Kit and Space Station Kit.

    cargo build --release -p agentengine-animation --example tidy
    python3 -I kits/level/base/art/convert.py <folder of the first> <folder of the second> [names]

One unit of the first becomes 0.75 m, so that a cell of 4 units is 3 m wide, and its walls are made a little lower, so
that a storey is 3 m high. One unit of the second, which has furniture for cells of 1 unit, becomes 2 m. What the kits
lack is made of boxes in their colours: windows, ceilings, stairs, crates, lockers, racks, benches and plants.
"""
import json, math, pathlib, struct, subprocess, sys, tempfile

HERE = pathlib.Path(__file__).resolve()
PIECE, ENGINE = HERE.parents[1], HERE.parents[4]
CELL = 4.0
# Places on the picture of the first kit.
LIGHT, PALE, DARK, DEEP = (0.72, 0.6), (0.72, 0.53), (0.59, 0.56), (0.59, 0.7)
YELLOW, WHITE, BLACK, SKY = (0.09, 0.66), (0.84, 0.56), (0.28, 0.7), (0.09, 0.1)
ORANGE, EARTH, GREEN, DARK_GREEN = (0.72, 0.35), (0.1, 0.42), (0.47, 0.29), (0.47, 0.42)


def read(file, wanted=None):
    """The triangles of a model, each with three corners of (place, normal, place on the picture)."""
    data = file.read_bytes()
    size = struct.unpack_from("<I", data, 12)[0]
    gltf, data = json.loads(data[20:20 + size]), data[28 + size:]
    kinds, wide = {5126: "f", 5125: "I", 5123: "H", 5121: "B"}, {"SCALAR": 1, "VEC2": 2, "VEC3": 3}

    def rows(index):
        accessor = gltf["accessors"][index]
        view, form = gltf["bufferViews"][accessor["bufferView"]], kinds[accessor["componentType"]]
        form = "<" + form * wide[accessor["type"]]
        start = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        step = view.get("byteStride", struct.calcsize(form))
        return [struct.unpack_from(form, data, start + i * step) for i in range(accessor["count"])]

    found = []
    for node in gltf["nodes"]:
        if "mesh" not in node or (wanted and node.get("name") != wanted):
            continue
        for surface in gltf["meshes"][node["mesh"]]["primitives"]:
            lists = (rows(surface["attributes"][name]) for name in ("POSITION", "NORMAL", "TEXCOORD_0"))
            points = list(zip(*lists))
            corners = iter([points[i] for i, in rows(surface["indices"])])
            found += list(zip(corners, corners, corners))
    return found


def boxes(*parts):
    """Triangles of boxes, each from corner to corner in one colour, which gets darker to the ground."""
    found = []
    for low, high, color in parts:
        for axis in range(3):
            for end in (0, 1):
                a, b = [(1, 2), (2, 0), (0, 1)][axis]
                four = []
                for u, v in ((0, 0), (1, 0), (1, 1), (0, 1)):
                    point = [0.0, 0.0, 0.0]
                    point[axis], point[a], point[b] = (low, high)[end][axis], (low, high)[u][a], (low, high)[v][b]
                    four.append((tuple(point), tuple((2.0 * end - 1) * (i == axis) for i in range(3)), color))
                order = ((0, 1, 2), (0, 2, 3)) if end else ((0, 2, 1), (0, 3, 2))
                found += [tuple(four[i] for i in three) for three in order]
    return found


def half(triangles, side):
    """What is on one side of the middle, from left to right, and closed there."""
    found = []
    for three in triangles:
        inside, edge = [], []
        for one, other in zip(three, three[1:] + three[:1]):
            a, b = one[0][0] * side, other[0][0] * side
            if a >= 0:
                inside.append(one)
            if (a >= 0) != (b >= 0):
                part = a / (a - b)
                mixed = tuple(tuple(p + (q - p) * part for p, q in zip(*pair)) for pair in zip(one, other))
                inside.append(mixed)
                edge.append(mixed)
        found += [(inside[0], inside[i], inside[i + 1]) for i in range(1, len(inside) - 1)]
        if len(edge) == 2:
            # From the cut to the middle of the leaf.
            flat = [(point, (-side, 0.0, 0.0), DEEP) for point, _, _ in edge]
            flat += [((0.0, point[1], 0.0), (-side, 0.0, 0.0), DEEP) for point, _, _ in reversed(edge)]
            for order in ((0, 1, 2), (0, 2, 3)):
                face = tuple(flat[i] for i in order)
                found += [face, face[::-1]]
    return found


def without_floor(triangles):
    return [three for three in triangles if any(point[1] > 0.01 for point, _, _ in three)]


def window():
    """As deep as the wall of the kit, with an opening from 1 to 3.5 units."""
    ends = [((x, 0, -0.75), (x + 0.3, 4, 0), LIGHT) for x in (-2, 1.7)]
    frame = [((-1.7, 1, -0.5), (1.7, 1.13, -0.1), DARK), ((-1.7, 3.42, -0.5), (1.7, 3.55, -0.1), DARK),
             ((-1.7, 1.13, -0.5), (-1.57, 3.42, -0.1), DARK), ((1.57, 1.13, -0.5), (1.7, 3.42, -0.1), DARK)]
    return boxes(*ends, *frame, ((-2, 0, -0.95), (2, 0.2, 0), DEEP), ((-2, 0.2, -0.8), (2, 0.6, 0), DARK),
                 ((-1.7, 0.6, -0.6), (1.7, 1, 0), YELLOW), ((-1.7, 3.55, -0.6), (1.7, 4, 0), LIGHT))


def ceiling():
    """Its upper side is at 0. Beams on all four edges meet those of its neighbours."""
    beams = [((-2, -0.3, z), (2, -0.12, z + 0.25), LIGHT) for z in (-2, 1.75)]
    beams += [((x, -0.3, -1.75), (x + 0.25, -0.12, 1.75), LIGHT) for x in (-2, 1.75)]
    return boxes(((-2, -0.12, -2), (2, 0, 2), DARK), *beams, ((-1.2, -0.17, -1.2), (1.2, -0.12, 1.2), DEEP))


def lamp():
    """The frame of a light for the middle of a ceiling."""
    return boxes(((-0.9, -0.3, -0.35), (0.9, -0.12, -0.22), PALE), ((-0.9, -0.3, 0.22), (0.9, -0.12, 0.35), PALE),
                 ((-1.05, -0.3, -0.35), (-0.9, -0.12, 0.35), PALE), ((0.9, -0.3, -0.35), (1.05, -0.12, 0.35), PALE))


def stairs():
    """Ten steps, 3 m up on 6 m. They begin at the origin and rise to -Z."""
    parts = []
    for i in range(10):
        front, top = -0.8 * i, 0.4 * (i + 1)
        parts += [((-1.6, 0, front - 0.8), (1.6, top, front), DARK),
                  ((-1.45, top, front - 0.16), (1.45, top + 0.02, front - 0.04), YELLOW)]
    rails = []
    for i in range(5):
        front, top = -1.6 * i, 0.8 * (i + 1)
        rails += [((x, 0, front - 1.6), (x + 0.2, top + 0.35, front), LIGHT) for x in (-1.8, 1.6)]
    return boxes(*parts, *rails)


def rail():
    """Along X, on the edge of a floor."""
    posts = [((x - 0.1, 0, -0.1), (x + 0.1, 1.2, 0.1), DARK) for x in (-1.9, 0, 1.9)]
    return boxes(*posts, ((-2, 1.2, -0.14), (2, 1.38, 0.14), YELLOW), ((-2, 0.55, -0.05), (2, 0.65, 0.05), LIGHT),
                 ((-2, 0, -0.16), (2, 0.14, 0.16), DARK))


def crate():
    frame = []
    for x in (-0.75, 0.55):
        for z in (-0.75, 0.55):
            frame.append(((x, 0, z), (x + 0.2, 1.4, z + 0.2), LIGHT))
        frame += [((x, y, -0.55), (x + 0.2, y + 0.2, 0.55), LIGHT) for y in (0, 1.2)]
        frame += [((-0.55, y, x), (0.55, y + 0.2, x + 0.2), LIGHT) for y in (0, 1.2)]
    return boxes(((-0.67, 0.08, -0.67), (0.67, 1.32, 0.67), DARK), *frame, ((-0.7, 0.55, -0.7), (0.7, 0.75, 0.7), YELLOW))


def case():
    """A box for supplies, 1.2 m wide, without its lid."""
    ends = [((x, 0, -0.5), (x + 0.16, 0.62, 0.5), LIGHT) for x in (-0.8, 0.64)]
    return boxes(((-0.72, 0.06, -0.44), (0.72, 0.6, 0.44), DARK), *ends, ((-0.3, 0.2, -0.48), (0.3, 0.42, 0.48), YELLOW))


def case_lid():
    """Its origin is at the hinge."""
    ends = [((x, 0, -1), (x + 0.16, 0.26, 0), LIGHT) for x in (-0.8, 0.64)]
    return boxes(((-0.72, 0, -0.96), (0.72, 0.2, -0.04), DARK), *ends, ((-0.3, 0, -1.03), (0.3, 0.23, 0), YELLOW))


def locker():
    """Two doors, 1.2 m wide. It looks to -Z, and its back is at 0.4."""
    parts = [((-0.8, 0, -0.32), (0.8, 0.16, 0.4), DEEP), ((-0.8, 0.16, -0.3), (0.8, 2.75, 0.4), DARK),
             ((-0.84, 2.75, -0.4), (0.84, 2.9, 0.4), LIGHT)]
    for x in (-0.75, 0.03):
        parts += [((x, 0.22, -0.4), (x + 0.72, 2.7, -0.28), PALE), ((x + 0.1, 0.5, -0.42), (x + 0.62, 1.5, -0.38), LIGHT)]
        parts += [((x + 0.14, y, -0.42), (x + 0.58, y + 0.07, -0.38), DEEP) for y in (2.1, 2.24, 2.38)]
    parts += [((x, 1.62, -0.47), (x + 0.09, 1.95, -0.38), YELLOW) for x in (-0.17, 0.08)]
    return boxes(*parts)


def rack():
    """Three boards with what a base needs, 2 m wide."""
    parts = [((x, 0, z), (x + 0.12, 2.7, z + 0.12), DARK) for x in (-1.35, 1.23) for z in (-0.42, 0.3)]
    parts += [((-1.35, y, -0.45), (1.35, y + 0.09, 0.45), LIGHT) for y in (0.2, 1.05, 1.9)]
    parts += [((-1.35, y, -0.46), (1.35, y + 0.09, -0.43), YELLOW) for y in (0.2, 1.05, 1.9)]
    for x, y, wide, high, color in ((-1.15, 0.29, 0.9, 0.6, DARK), (-0.1, 0.29, 0.5, 0.45, ORANGE), (0.5, 0.29, 0.6, 0.62, PALE),
                                    (-1.1, 1.14, 0.55, 0.42, WHITE), (-0.4, 1.14, 0.55, 0.42, WHITE),
                                    (0.35, 1.14, 0.8, 0.6, ORANGE), (-1.0, 1.99, 1.1, 0.35, PALE), (0.45, 1.99, 0.5, 0.5, DARK)):
        parts += [((x, y, -0.34), (x + wide, y + high, 0.3), color),
                  ((x + wide * 0.3, y + high * 0.45, -0.36), (x + wide * 0.7, y + high * 0.7, -0.33), LIGHT)]
    return boxes(*parts)


def bench():
    """A seat for three with a back, 1.9 m wide."""
    parts = [((x, 0, -0.35), (x + 0.2, 0.42, 0.4), DARK) for x in (-1.05, 0.85)]
    parts += [((-1.27, 0.4, -0.5), (1.27, 0.5, 0.5), LIGHT), ((-1.27, 0.5, 0.36), (1.27, 1.45, 0.52), LIGHT)]
    parts += [((x, 0.5, -0.5), (x + 0.8, 0.68, 0.34), ORANGE) for x in (-1.24, -0.4, 0.44)]
    parts += [((x, 0.74, 0.22), (x + 0.8, 1.38, 0.37), ORANGE) for x in (-1.24, -0.4, 0.44)]
    return boxes(*parts)


def leaves(x, y, z, count, long, wide, up, color, turn=0.0):
    """A plant of leaves that bend outwards. Each is seen from both sides."""
    found = []
    for i in range(count):
        way = turn + math.tau * i / count
        along, across = (math.cos(way), math.sin(way)), (-math.sin(way), math.cos(way))
        rows = []
        for part, spread, high in ((0.0, 0.4, 0.0), (0.3, 1.0, 0.62), (0.7, 0.85, 1.0), (1.0, 0.06, 0.84)):
            middle = (x + along[0] * long * part, y + up * high, z + along[1] * long * part)
            rows.append([(middle[0] + across[0] * side * wide * spread, middle[1] + (0.12 * wide if side else 0),
                          middle[2] + across[1] * side * wide * spread) for side in (-0.5, 0, 0.5)])
        for low, high in zip(rows, rows[1:]):
            for a in (0, 1):
                four = [low[a], low[a + 1], high[a + 1], high[a]]
                for order in ((0, 1, 2), (0, 2, 3)):
                    face = tuple((four[k], (0.0, 1.0, 0.0), color) for k in order)
                    found += [face, tuple((point, (0.0, 0.8, 0.0), DARK_GREEN) for point, _, _ in face[::-1])]
    return found


def planter():
    """A trough with vegetables, 1.8 m wide, below a rail for a lamp."""
    trough = [((-1.2, 0, -0.45), (1.2, 0.12, 0.45), DEEP), ((-1.2, 0.12, -0.5), (1.2, 0.85, -0.38), PALE),
              ((-1.2, 0.12, 0.38), (1.2, 0.85, 0.5), PALE), ((-1.2, 0.12, -0.38), (-1.08, 0.85, 0.38), PALE),
              ((1.08, 0.12, -0.38), (1.2, 0.85, 0.38), PALE), ((-1.2, 0.36, -0.53), (1.2, 0.5, -0.49), YELLOW),
              ((-1.1, 0.12, -0.4), (1.1, 0.72, 0.4), EARTH)]
    rail = [((x, 0.8, 0.4), (x + 0.1, 2.25, 0.5), DARK) for x in (-1.2, 1.1)]
    rail += [((-1.2, 2.15, -0.15), (1.2, 2.27, 0.5), LIGHT)]
    plants = []
    for i in range(4):
        x = -0.81 + 0.54 * i
        if i % 2:
            plants += leaves(x, 0.7, 0, 5, 0.4, 0.24, 0.85, GREEN, i) + leaves(x, 0.7, 0, 4, 0.22, 0.2, 1.1, GREEN, i + 0.6)
        else:
            plants += leaves(x, 0.7, 0, 7, 0.36, 0.3, 0.36, GREEN, i) + leaves(x, 0.72, 0, 5, 0.2, 0.26, 0.42, GREEN, i + 0.4)
    return boxes(*trough, *rail) + plants


def plant():
    """A large one in a pot, for a corner or a hall."""
    pot = boxes(((-0.42, 0, -0.42), (0.42, 0.1, 0.42), DEEP), ((-0.46, 0.1, -0.46), (0.46, 0.75, 0.46), WHITE),
                ((-0.48, 0.28, -0.48), (0.48, 0.4, 0.48), YELLOW), ((-0.38, 0.75, -0.38), (0.38, 0.77, 0.38), EARTH))
    return pot + leaves(0, 0.75, 0, 7, 1.0, 0.46, 0.55, DARK_GREEN) + leaves(0, 0.75, 0, 6, 0.85, 0.44, 1.1, GREEN, 0.5) \
        + leaves(0, 0.75, 0, 4, 0.5, 0.36, 1.6, GREEN, 0.2)


def screen():
    """A square of one metre that looks to -Z, with all of a picture on it."""
    corners = [((x / 3, y / 3, 0.0), (0.0, 0.0, -1.0), (0.5 - x / 4, 0.5 - y / 4))
               for x, y in ((-2, -2), (-2, 2), (2, 2), (2, -2))]
    return [(corners[0], corners[1], corners[2]), (corners[0], corners[2], corners[3])]


# New name: how it is made of the folder of the first kit. `turn` is in degrees, and `tall` makes it so many times higher.
WALL, GATE = 4 / 4.25, 4 / 4.62
ROOMS = {
    "wall": ("template-wall", 0, WALL),
    "wall-detail": ("template-wall-detail-a", 0, WALL),
    "corner": ("template-corner", 90, WALL),
    "outer": ("template-wall-corner", 270, WALL),
    "column": ("template-detail", 0, 4 / 4.23),
    "floor": ("template-floor", 0, 1),
    "floor-panel": ("template-floor-detail", 0, 1),
    "floor-vent": ("template-floor-detail-a", 0, 1),
    "cables": ("cables", 180, 1),
    "gate": ("gate", 0, GATE),
    "door-left": ("gate-door-window", 0, GATE),
    "door-right": ("gate-door-window", 0, GATE),
    "heavy-left": ("gate-door", 0, GATE),
    "heavy-right": ("gate-door", 0, GATE),
}
MADE = {"window": window, "ceiling": ceiling, "lamp": lamp, "stairs": stairs, "rail": rail, "crate": crate, "case": case,
        "case-lid": case_lid, "screen": screen, "locker": locker, "rack": rack, "bench": bench, "planter": planter, "plant": plant}
THINGS = {
    "bed": "bed-single", "blanket": "bed-single-cover", "chair": "chair-armrest-headrest", "stool": "chair",
    "computer": "computer", "console": "computer-screen", "server": "computer-system", "desk": "computer-wide",
    "barrel": "container", "tank": "container-tall", "barrel-wide": "container-wide", "capsule": "container-flat",
    "capsule-open": "container-flat-open", "display": "display-wall", "display-wide": "display-wall-wide",
    "table": "table", "table-large": "table-large", "table-map": "table-display", "table-planet": "table-display-planet",
    "pipe": "pipe", "pipe-bend": "pipe-bend", "pipe-ring": "pipe-ring-colored", "frame": "structure",
    "switch": "wall-switch", "skip": "skip", "skip-full": "skip-rocks", "bed-double": "bed-double", "blanket-double": "bed-double-cover", "counter": "table-inset",
}


def write(folder, name, triangles, picture):
    """A model with one picture beside it, for `tidy`."""
    (folder / "picture.png").write_bytes(picture.read_bytes())
    corners = [corner for three in triangles for corner in three]
    lists = [("VEC3", [c[0] for c in corners]), ("VEC3", [c[1] for c in corners]), ("VEC2", [c[2] for c in corners])]
    data, views, accessors = b"", [], []
    for shape, rows in lists:
        packed = b"".join(struct.pack("<" + "f" * len(row), *row) for row in rows)
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(packed)})
        accessors.append({"bufferView": len(views) - 1, "componentType": 5126, "type": shape, "count": len(rows)})
        data += packed
    sides = list(zip(*lists[0][1]))
    accessors[0].update({"min": [min(side) for side in sides], "max": [max(side) for side in sides]})
    (folder / "model.bin").write_bytes(data)
    surface = {"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}, "material": 0}
    file = folder / f"{name}.gltf"
    file.write_text(json.dumps({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"name": name, "mesh": 0}],
        "meshes": [{"primitives": [surface]}], "accessors": accessors, "bufferViews": views,
        "materials": [{"name": "colormap", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0}}],
        "textures": [{"source": 0}], "images": [{"uri": "picture.png"}],
        "buffers": [{"uri": "model.bin", "byteLength": len(data)}]}))
    return file


def main(rooms, things, wanted):
    models, pictures = PIECE / "assets/models/base", PIECE / "assets/textures"
    total = 0

    def tidy(name, file, scale, turn, picture, *more):
        nonlocal total
        out = models / f"{name}.glb"
        command = [ENGINE / "target/release/examples/tidy", file, "--out", out, "--share", pictures / picture, "--scale", scale,
                   "--turn", turn, "--texture", 256, "--picture", "webp", *more]
        done = subprocess.run([str(part) for part in command], capture_output=True, text=True, cwd=ENGINE)
        if done.returncode:
            sys.exit(f"{name}: {done.stderr}")
        faces = next(line for line in done.stdout.splitlines() if line.startswith("surfaces"))
        total += out.stat().st_size
        print(f"{name}: {out.stat().st_size / 1000:.1f} KB, {faces}")

    colors = rooms / "Textures/colormap.png"
    for name in [name for name in [*ROOMS, *MADE] if not wanted or name in wanted]:
        source, turn, tall = ROOMS.get(name, (None, 0, 1))
        if name in MADE:
            triangles = MADE[name]()
        elif "left" in name or "right" in name:
            triangles = half(read(rooms / f"{source}.glb", "door"), 1 if "right" in name else -1)
        else:
            triangles = read(rooms / f"{source}.glb")
            if name == "corner":
                triangles = without_floor(triangles)
        triangles = [tuple(((x, y * tall, z), normal, at) for (x, y, z), normal, at in three) for three in triangles]
        with tempfile.TemporaryDirectory() as folder:
            tidy(name, write(pathlib.Path(folder), name, triangles, colors), 0.75, turn, "base.webp", "--ground", "false")
    for name, source in THINGS.items():
        if not wanted or name in wanted:
            tidy(name, things / f"{source}.glb", 2, 180, "base-things.webp", *(["--center", "true"] if "planet" in name else []))
    print(f"{total / 1000:.0f} KB")


main(*(pathlib.Path(folder).resolve() for folder in sys.argv[1:3]), sys.argv[3:])
