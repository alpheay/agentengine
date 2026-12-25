"""Things of several packs with one small picture for all of them. Used by the `make.py` of `level/nature`,
`level/platforms`, `level/track` and `level/home`.

The packs of this family colour a thing by a grid of colour runs, light at the top and dark at the bottom, or by a plain
colour for each material. Here every colour gets a name, and the names become an 8 x 8 grid of runs in one new picture.
So all things of a piece share a picture and a material, and another picture with the same names is another season.
"""
import base64
import json
import math
import pathlib
import struct
import subprocess
import sys
import tempfile

from PIL import Image

HERE = pathlib.Path(__file__).resolve()
ENGINE = HERE.parents[4]
sys.path.insert(0, str(ENGINE / "kits/prop/treasure/art"))
from shapes import Shape, cross, dot, minus, plus, times, unit  # noqa: E402,F401

GRID, CELL = 8, 32


# --- Colours -------------------------------------------------------------------------------------------------------


def rgb(text):
    return tuple(int(text[i:i + 2], 16) for i in (1, 3, 5))


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


class Palette:
    """Names of colours, each a run from its light at the top to its shade at the bottom: `("#8fc93a", "#1f8a4c")`."""

    def __init__(self, colors):
        self.colors = dict(colors)
        self.names = list(self.colors)
        if len(self.names) > GRID * GRID:
            sys.exit(f"{len(self.names)} colours are too many for one picture")

    def place(self, name, high):
        """Where a corner finds its colour. `high` is 1 for the light and 0 for the shade."""
        i = self.names.index(name)
        # Away from the edge of the cell, so that no neighbour shines through from afar.
        inside = 0.08 + 0.84 * (1 - min(max(high, 0.0), 1.0))
        return (i % GRID + 0.5) / GRID, (i // GRID + inside) / GRID

    def picture(self, path, other=None):
        """Write the picture, or that of another season: some names with other colours."""
        colors = {**self.colors, **(other or {})}
        rows = (len(self.names) + GRID - 1) // GRID
        image = Image.new("RGB", (GRID * CELL, GRID * CELL))
        texels = image.load()
        for y in range(GRID * CELL):
            for x in range(GRID * CELL):
                i = min(y // CELL, rows - 1) * GRID + x // CELL
                run = [rgb(c) if isinstance(c, str) else c for c in colors[self.names[min(i, len(self.names) - 1)]]]
                t = min(max(((y % CELL + 0.5) / CELL - 0.08) / 0.84, 0), 1) * (len(run) - 1)
                k = min(int(t), len(run) - 2)
                texels[x, y] = tuple(round(v) for v in mix(run[k], run[k + 1], t - k))
        path.parent.mkdir(parents=True, exist_ok=True)
        image.save(path, lossless=True, quality=100, method=6) if path.suffix == ".webp" else image.save(path)


class Runs:
    """The colour runs in the picture of a pack: which place belongs to which name."""

    def __init__(self, columns, rows, names):
        self.columns, self.rows, self.names = columns, rows, names

    def at(self, u, v):
        u, v = u % 1.0, v % 1.0
        column, row = min(int(u * self.columns), self.columns - 1), min(int(v * self.rows), self.rows - 1)
        name = self.names.get((column, row))
        return name or f"{column},{row}", 1 - (v * self.rows - row)


# --- Things --------------------------------------------------------------------------------------------------------


class Thing:
    """Triangles. A corner is (place, normal, name of its colour, how light it is from 0 to 1)."""

    def __init__(self, corners=()):
        self.corners = list(corners)

    def add(self, other, at=(0, 0, 0), turn=0.0, scale=1.0, tilt=0.0):
        """Another thing, tilted around X, turned to the left, scaled and moved."""
        size = scale if isinstance(scale, tuple) else (scale,) * 3
        a, b = math.radians(turn), math.radians(tilt)

        def way(p):
            x, y, z = p[0], p[1] * math.cos(b) - p[2] * math.sin(b), p[1] * math.sin(b) + p[2] * math.cos(b)
            return x * math.cos(a) + z * math.sin(a), y, z * math.cos(a) - x * math.sin(a)

        for p, n, name, high in other.corners:
            p = way((p[0] * size[0], p[1] * size[1], p[2] * size[2]))
            n = unit(way((n[0] / size[0], n[1] / size[1], n[2] / size[2])))
            self.corners.append((plus(p, at), n, name, high))
        return self

    def moved(self, at=(0, 0, 0), turn=0.0, scale=1.0, tilt=0.0):
        return Thing().add(self, at, turn, scale, tilt)

    def bounds(self):
        points = [corner[0] for corner in self.corners]
        return [min(p[k] for p in points) for k in range(3)], [max(p[k] for p in points) for k in range(3)]

    def grounded(self, center=False):
        """On the ground, and with its middle above the origin if `center`."""
        low, high = self.bounds()
        middle = [-(low[k] + high[k]) / 2 for k in range(3)] if center else (0, 0, 0)
        return self.moved((middle[0], -low[1], middle[2]))

    def named(self, names):
        """Other names for some colours."""
        self.corners = [(p, n, names.get(name, name), high) for p, n, name, high in self.corners]
        return self

    def only(self, wanted):
        """The triangles whose corners all fulfil a condition: `lambda place: place[1] > 1`."""
        kept = Thing()
        for i in range(0, len(self.corners), 3):
            if all(wanted(corner[0]) for corner in self.corners[i:i + 3]):
                kept.corners += self.corners[i:i + 3]
        return kept

    def of(self, colors, inside=True):
        kept = Thing()
        for i in range(0, len(self.corners), 3):
            if (self.corners[i][2] in colors) == inside:
                kept.corners += self.corners[i:i + 3]
        return kept

    def lit(self, low=None, high=None):
        """Lighter with its height instead of as its pack has it, from 0 at `low` to 1 at `high`."""
        bounds = self.bounds()
        low = bounds[0][1] if low is None else low
        high = bounds[1][1] if high is None else high
        size = max(high - low, 1e-6)
        self.corners = [(p, n, name, (p[1] - low) / size) for p, n, name, _ in self.corners]
        return self


def drawn(shape, low=None, high=None):
    """A `Shape` of shapes.py, whose colours are names here."""
    normals, around, thing = [], {}, Thing()
    for index, (points, _, _) in enumerate(shape.faces):
        n = (0.0, 0.0, 0.0)
        for i in range(1, len(points) - 1):
            n = plus(n, cross(minus(points[i], points[0]), minus(points[i + 1], points[0])))
        normals.append((unit(n), math.sqrt(dot(n, n))))
        for p in points:
            around.setdefault(tuple(round(v, 5) for v in p), []).append(index)
    for index, (points, color, soft) in enumerate(shape.faces):
        own, size = normals[index]
        if size < 1e-12:
            continue
        corners = []
        for p in points:
            total = (0.0, 0.0, 0.0)
            for other in around[tuple(round(v, 5) for v in p)]:
                n, much = normals[other]
                if other == index or (soft > 0 and dot(n, own) >= math.cos(math.radians(soft))):
                    total = plus(total, times(n, much))
            corners.append((p, unit(total), color, 1.0))
        for i in range(1, len(corners) - 1):
            thing.corners += [corners[0], corners[i], corners[i + 1]]
    return thing.lit(low, high)


def load(path, runs, only=None, drop=(), origin=False):
    """A model of a pack. `only` is a node that is taken alone, with its own origin if `origin`, and `drop` names some to
    leave out."""
    path = pathlib.Path(path)
    if path.suffix == ".glb":
        raw = path.read_bytes()
        size = struct.unpack_from("<I", raw, 12)[0]
        gltf, buffers = json.loads(raw[20:20 + size]), [raw[28 + size:]]
    else:
        gltf = json.loads(path.read_text())
        buffers = [base64.b64decode(buffer["uri"].split(",", 1)[1]) if buffer["uri"].startswith("data:") else
            (path.parent / buffer["uri"]).read_bytes() for buffer in gltf["buffers"]]

    def read(index):
        accessor = gltf["accessors"][index]
        view = gltf["bufferViews"][accessor["bufferView"]]
        kind = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}[accessor["componentType"]]
        count = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[accessor["type"]]
        form = "<" + kind * count
        step = view.get("byteStride", struct.calcsize(form))
        start = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        rows = [struct.unpack_from(form, buffers[view["buffer"]], start + i * step) for i in range(accessor["count"])]
        if accessor.get("normalized"):
            most = {"b": 127, "B": 255, "h": 32767, "H": 65535}[kind]
            rows = [tuple(max(v / most, -1) for v in row) for row in rows]
        return rows

    def matrix(node):
        if "matrix" in node:
            m = node["matrix"]
            return [[m[c * 4 + r] for c in range(4)] for r in range(4)]
        t, (x, y, z, w), s = (node.get(key, usual) for key, usual in
            (("translation", [0, 0, 0]), ("rotation", [0, 0, 0, 1]), ("scale", [1, 1, 1])))
        turn = [[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
            [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
            [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]]
        return [[turn[i][j] * s[j] for j in range(3)] + [t[i]] for i in range(3)] + [[0, 0, 0, 1]]

    thing = Thing()

    def visit(index, above, inside):
        node = gltf["nodes"][index]
        name = node.get("name")
        if name in drop:
            return
        inside = inside or only is None or name == only
        own = matrix(node)
        if name == only and origin:
            own = [[float(i == j) for j in range(4)] for i in range(4)]
            above = own
        place = [[sum(above[i][k] * own[k][j] for k in range(4)) for j in range(4)] for i in range(4)]
        if "mesh" in node and inside:
            for surface in gltf["meshes"][node["mesh"]]["primitives"]:
                which = surface["attributes"]
                points, normals = read(which["POSITION"]), read(which["NORMAL"])
                material = gltf["materials"][surface["material"]]["name"] if "material" in surface else ""
                uv = read(which["TEXCOORD_0"]) if "TEXCOORD_0" in which else None
                order = [i for i, in read(surface["indices"])] if "indices" in surface else range(len(points))
                for i in order:
                    p, n = points[i], normals[i]
                    at = tuple(sum(place[r][k] * p[k] for k in range(3)) + place[r][3] for r in range(3))
                    way = unit(tuple(sum(place[r][k] * n[k] for k in range(3)) for r in range(3)))
                    color, light = runs.at(*uv[i]) if isinstance(runs, Runs) else (runs.get(material, material), 1.0)
                    thing.corners.append((at, way, color, light))
        for child in node.get("children", []):
            visit(child, place, inside)

    still = [[float(i == j) for j in range(4)] for i in range(4)]
    for root in gltf["scenes"][gltf.get("scene", 0)]["nodes"]:
        visit(root, still, False)
    if not thing.corners:
        sys.exit(f"{path.name} has nothing called {only}")
    return thing


def write(path, thing, palette, picture):
    """A plain GLB, for `tidy` to make it small."""
    known, points, normals, places, order = {}, [], [], [], []
    for p, n, name, high in thing.corners:
        if name not in palette.colors:
            sys.exit(f"{path.name}: nobody knows the colour {name}")
        place = palette.place(name, high)
        key = tuple(round(v, 5) for v in (*p, *n, *place))
        if key not in known:
            known[key] = len(points)
            points.append(p), normals.append(n), places.append(place)
        order.append((known[key],))
    lists = [(points, "fff", 5126, "VEC3"), (normals, "fff", 5126, "VEC3"), (places, "ff", 5126, "VEC2"),
        (order, "I", 5125, "SCALAR")]
    data, views, accessors = b"", [], []
    for rows, kind, number, shape in lists:
        packed = b"".join(struct.pack("<" + kind, *row) for row in rows)
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(packed)})
        accessors.append({"bufferView": len(views) - 1, "componentType": number, "type": shape, "count": len(rows)})
        data += packed + b"\0" * (-len(packed) % 4)
    sides = list(zip(*points))
    accessors[0] |= {"min": [min(side) for side in sides], "max": [max(side) for side in sides]}
    image = picture.read_bytes()
    views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(image)})
    data += image + b"\0" * (-len(image) % 4)
    text = json.dumps({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": [{"name": path.stem, "mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}, "indices": 3,
            "material": 0}]}],
        "materials": [{"name": "colors", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0},
            "metallicFactor": 0, "roughnessFactor": 0.8}}],
        "textures": [{"source": 0}], "images": [{"bufferView": 4, "mimeType": "image/png"}],
        "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": len(data)}]}).encode()
    text += b" " * (-len(text) % 4)
    path.write_bytes(struct.pack("<III", 0x46546C67, 2, 28 + len(text) + len(data)) +
        struct.pack("<II", len(text), 0x4E4F534A) + text + struct.pack("<II", len(data), 0x004E4942) + data)


def ship(piece, folder, things, palette, seasons=None, wanted=()):
    """Write all things to `assets/models/<folder>/`, and the picture to `assets/textures/<folder>/`. The first season is
    the one that the models name."""
    tidy = pathlib.Path(__import__("os").environ.get("TIDY", ENGINE / "target/release/examples/tidy"))
    models, textures = piece / "assets/models" / folder, piece / "assets/textures" / folder
    models.mkdir(parents=True, exist_ok=True)
    seasons = seasons or {"colors": {}}
    first = next(iter(seasons))
    total = 0
    with tempfile.TemporaryDirectory() as temporary:
        temporary = pathlib.Path(temporary)
        palette.picture(temporary / "colors.png")
        for name, thing in things.items():
            if wanted and name not in wanted:
                continue
            thing = thing() if callable(thing) else thing
            raw, out = temporary / f"{name}.glb", models / f"{name}.glb"
            write(raw, thing, palette, temporary / "colors.png")
            done = subprocess.run([str(v) for v in (tidy, raw, "--out", out, "--share", textures / f"{first}.webp",
                "--ground", "false", "--turn", 0, "--texture", 256, "--picture", "webp", "--one_side", "true")],
                capture_output=True, text=True, cwd=ENGINE)
            if done.returncode:
                sys.exit(f"{name}: {done.stderr}")
            low, high = thing.bounds()
            total += out.stat().st_size
            print(f"{name}: {out.stat().st_size / 1000:.1f} KB, {len(thing.corners) // 3} triangles, "
                f"{' x '.join(f'{b - a:.2f}' for a, b in zip(low, high))} m from y {low[1]:.2f}")
    for season, colors in seasons.items():
        palette.picture(textures / f"{season}.webp", colors)
    pictures = sum(file.stat().st_size for file in textures.iterdir())
    print(f"{len(things)} things, {total / 1000:.0f} KB, and {pictures / 1000:.1f} KB of pictures")
