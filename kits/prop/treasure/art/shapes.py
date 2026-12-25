"""Small round and cut things as GLB files, with the Python that every computer has. Used by the `make.py` beside it and
by that of `prop/tools`. A colour is a column of one small picture, lighter at the top of the thing than at its foot,
like in the packs that these things lie beside."""
import json
import math
import struct
import zlib

TAU = math.tau


def rgb(text):
    return [int(text[i:i + 2], 16) for i in (1, 3, 5)]


class Shape:
    """Faces with a colour each. `soft` is the largest angle between two faces that look like one round surface."""

    def __init__(self):
        self.faces = []    # points, colour, soft

    def face(self, points, color, soft=0.0):
        self.faces.append(([tuple(p) for p in points], color, soft))
        return self

    def add(self, other, at=(0, 0, 0), turn=(0, 0, 0), scale=1.0):
        """Another shape, scaled, turned around X, then Y, then Z in degrees, and moved."""
        a, b, c = (math.radians(d) for d in turn)

        def put(p):
            x, y, z = (v * scale for v in p)
            y, z = y * math.cos(a) - z * math.sin(a), y * math.sin(a) + z * math.cos(a)
            x, z = x * math.cos(b) + z * math.sin(b), z * math.cos(b) - x * math.sin(b)
            x, y = x * math.cos(c) - y * math.sin(c), x * math.sin(c) + y * math.cos(c)
            return x + at[0], y + at[1], z + at[2]

        self.faces += [([put(p) for p in points], color, soft) for points, color, soft in other.faces]
        return self

    def rings(self, rings, colors, soft=50.0, around=True):
        """Skin between rings of points, from the first to the last one. A ring of one point is a tip."""
        colors = [colors] * (len(rings) - 1) if isinstance(colors, str) else colors
        for (low, high), color in zip(zip(rings, rings[1:]), colors):
            n = max(len(low), len(high))
            for i in range(n if around else n - 1):
                k = (i + 1) % n
                if len(low) == 1:
                    self.face([low[0], high[k], high[i]], color, soft)
                elif len(high) == 1:
                    self.face([low[i], low[k], high[0]], color, soft)
                else:
                    self.face([low[i], low[k], high[k], high[i]], color, soft)
        return self

    def lathe(self, outline, colors, sides=12, soft=50.0, bend=None):
        """Turn an outline of [radius, height] around Y, from the bottom to the top. `bend` changes each point."""
        rings = []
        for radius, height in outline:
            count = 1 if radius < 1e-6 else sides
            ring = [(radius * math.sin(TAU * i / sides), height,
                radius * math.cos(TAU * i / sides)) for i in range(count)]
            rings.append([bend(p) for p in ring] if bend else ring)
        return self.rings(rings, colors, soft)

    def tube(self, points, radius, color, sides=6, closed=False, soft=70.0):
        """A round bar along points, `radius` thick, or with one radius for each point."""
        n = len(points)
        radii = radius if isinstance(radius, list) else [radius] * n
        rings = []
        side = None
        for i, p in enumerate(points):
            before = points[i - 1] if i or closed else p
            after = points[(i + 1) % n] if i + 1 < n or closed else p
            way = unit(minus(after, before))
            if side is None:
                side = cross(way, (0, 1, 0)) if abs(way[1]) < 0.9 else cross(way, (1, 0, 0))
            side = unit(minus(side, times(way, dot(side, way))))
            up = cross(way, side)
            rings.append([
                plus(p, plus(times(side, radii[i] * math.cos(TAU * k / sides)),
                    times(up, radii[i] * math.sin(TAU * k / sides))))
                for k in range(sides)
            ])
        if closed:
            return self.rings(rings + [rings[0]], color, soft)
        return self.rings([[points[0]]] + rings + [[points[-1]]], color, soft)

    def box(self, size, color, at=(0, 0, 0), bevel=0.0):
        """A box whose edges are cut by `bevel`."""
        x, y, z = (s / 2 for s in size)
        b = bevel
        if b <= 0:
            low, high = [(-x, -y, z), (x, -y, z), (x, -y, -z), (-x, -y, -z)], [(-x, y, z), (x, y, z), (x, y, -z),
                (-x, y, -z)]
            box = Shape().rings([low, high], color, 0).face(high, color).face(low[::-1], color)
            return self.add(box, at)

        def ring(w, d, c, h):
            return [(-w + c, h, d), (w - c, h, d), (w, h, d - c), (w, h, -d + c), (w - c, h, -d), (-w + c, h, -d),
                (-w, h, -d + c), (-w, h, d - c)]

        rings = [ring(x - b, z - b, b * 0.6, -y), ring(x, z, b, -y + b), ring(x, z, b, y - b),
            ring(x - b, z - b, b * 0.6, y)]
        box = Shape().rings(rings, color, 0).face(rings[-1], color).face(rings[0][::-1], color)
        return self.add(box, at)

    def bounds(self):
        points = [p for face in self.faces for p in face[0]]
        return [min(p[k] for p in points) for k in range(3)], [max(p[k] for p in points) for k in range(3)]


def plus(a, b):
    return a[0] + b[0], a[1] + b[1], a[2] + b[2]


def minus(a, b):
    return a[0] - b[0], a[1] - b[1], a[2] - b[2]


def times(a, s):
    return a[0] * s, a[1] * s, a[2] * s


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def cross(a, b):
    return a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]


def unit(a):
    size = math.sqrt(dot(a, a))
    return times(a, 1 / size) if size > 1e-12 else (0.0, 1.0, 0.0)


def picture(columns, high=32):
    """A PNG with a column of 8 texels for each colour, from its light at the top to its shadow at the bottom."""
    wide = 8 * len(columns)
    rows = bytearray()
    for y in range(high):
        t = 1 - y / (high - 1)
        rows.append(0)
        for color in columns:
            light = 0.78 + 0.34 * t
            r, g, b = rgb(color)
            # Shadows are a little colder and light is a little warmer.
            texel = [r * light * (0.97 + 0.05 * t), g * light, b * light * (1.05 - 0.07 * t)]
            rows += bytes(max(0, min(255, round(v))) for v in texel) * 8

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    head = struct.pack(">IIBBBBB", wide, high, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND",
        b"")


def save(path, shape, plain=False):
    """Write a shape. A `plain` one has no picture: its colour comes from the `material` of the scene."""
    # Normals: of the face, or the mean of all faces around the point that are not too far from it.
    normals = []
    around = {}
    for index, (points, _, _) in enumerate(shape.faces):
        n = (0.0, 0.0, 0.0)
        for i in range(1, len(points) - 1):
            n = plus(n, cross(minus(points[i], points[0]), minus(points[i + 1], points[0])))
        normals.append((unit(n), math.sqrt(dot(n, n))))
        for p in points:
            around.setdefault(tuple(round(v, 5) for v in p), []).append(index)
    low, high = shape.bounds()
    colors = sorted({color for _, color, _ in shape.faces})
    at, up, uv, triangles, known = [], [], [], [], {}
    for index, (points, color, soft) in enumerate(shape.faces):
        own, _ = normals[index]
        corner = []
        for p in points:
            total = (0.0, 0.0, 0.0)
            for other in around[tuple(round(v, 5) for v in p)]:
                n, size = normals[other]
                if other == index or (soft > 0 and dot(n, own) >= math.cos(math.radians(soft))):
                    total = plus(total, times(n, size))
            n = unit(total)
            height = (p[1] - low[1]) / max(high[1] - low[1], 1e-6)
            place = ((colors.index(color) + 0.5) / len(colors), 0.02 + 0.96 * (1 - height))
            key = tuple(round(v, 5) for v in (*p, *n, *place))
            if key not in known:
                known[key] = len(at)
                at.append(p), up.append(n), uv.append(place)
            corner.append(known[key])
        triangles += [(corner[0], corner[i], corner[i + 1]) for i in range(1, len(corner) - 1)]

    data, views, accessors = b"", [], []

    def put(values, form, component, kind, **more):
        nonlocal data
        raw = b"".join(struct.pack("<" + form, *v) for v in values)
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(raw)})
        accessors.append({"bufferView": len(views) - 1, "componentType": component, "count": len(values), "type": kind,
            **more})
        data += raw + bytes(-len(raw) % 4)
        return len(accessors) - 1

    used = {"POSITION": put(at, "3f", 5126, "VEC3", min=low, max=high), "NORMAL": put(up, "3f", 5126, "VEC3")}
    material = {"name": "plain", "pbrMetallicRoughness": {"metallicFactor": 0, "roughnessFactor": 0.6}}
    file = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": [{"name": "thing", "mesh": 0}]}
    if not plain:
        used["TEXCOORD_0"] = put(uv, "2f", 5126, "VEC2")
        png = picture(colors)
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(png)})
        data += png + bytes(-len(png) % 4)
        file["images"] = [{"bufferView": len(views) - 1, "mimeType": "image/png"}]
        file["textures"] = [{"source": 0}]
        material["pbrMetallicRoughness"]["baseColorTexture"] = {"index": 0}
    flat = [(i,) for triangle in triangles for i in triangle]
    file["meshes"] = [{"primitives": [{"attributes": used, "indices": put(flat, "H", 5123, "SCALAR"), "material": 0}]}]
    file |= {"materials": [material], "accessors": accessors, "bufferViews": views,
        "buffers": [{"byteLength": len(data)}]}
    write(path, file, data)


def write(path, file, data):
    text = json.dumps(file, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    body = struct.pack("<II", len(text), 0x4E4F534A) + text + struct.pack("<II", len(data), 0x004E4942) + data
    with open(path, "wb") as out:
        out.write(struct.pack("<4sII", b"glTF", 2, 12 + len(body)) + body)
