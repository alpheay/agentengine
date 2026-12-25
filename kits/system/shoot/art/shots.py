"""Writes models/shot-arrow.glb, shot-grenade.glb and shot-rocket.glb: round bodies along -Z with colours on the corners.

python3 shots.py ../assets/models"""
import json, math, struct, sys


class Shape:
    def __init__(self):
        self.points, self.normals, self.colors, self.corners = [], [], [], []

    def point(self, at, normal, color):
        size = math.sqrt(sum(n * n for n in normal)) or 1
        self.points.append(at)
        self.normals.append([n / size for n in normal])
        self.colors.append(color)
        return len(self.points) - 1

    def turned(self, rings, sides):
        """A body around Z: each ring is (z, radius, colour of what follows). Two rings at one place make an edge."""
        for (z, r, color), (z2, r2, _) in zip(rings, rings[1:]):
            slope = (r2 - r, z2 - z)
            first = len(self.points)
            for side in range(sides + 1):
                turn = 2 * math.pi * side / sides
                x, y = math.cos(turn), math.sin(turn)
                normal = (-x * slope[1], -y * slope[1], slope[0])
                self.point((x * r, y * r, z), normal, color)
                self.point((x * r2, y * r2, z2), normal, color)
            for side in range(sides):
                a, b, c, d = (first + side * 2 + n for n in range(4))
                self.corners += [a, b, c, c, b, d]

    def plate(self, outline, normal, color):
        """A flat piece, seen from both sides."""
        for way in (1, -1):
            first = [self.point(p, [n * way for n in normal], color) for p in outline]
            for n in range(1, len(first) - 1):
                self.corners += [first[0], first[n], first[n + 1]] if way > 0 else [first[0], first[n + 1], first[n]]

    def write(self, path, rough, metal=0.0):
        count = len(self.points)
        pieces = [
            b"".join(struct.pack("<3f", *p) for p in self.points),
            b"".join(struct.pack("<3f", *n) for n in self.normals),
            b"".join(struct.pack("<4B", *(round(255 * linear(c)) for c in color), 255) for color in self.colors),
            struct.pack(f"<{len(self.corners)}H", *self.corners),
        ]
        data, views = b"", []
        for piece in pieces:
            views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(piece)})
            data += piece + b"\0" * (-len(piece) % 4)
        low, high = ([f(p[i] for p in self.points) for i in range(3)] for f in (min, max))
        material = {"pbrMetallicRoughness": {"roughnessFactor": rough, "metallicFactor": metal}}
        attributes = {"POSITION": 0, "NORMAL": 1, "COLOR_0": 2}
        gltf = {
            "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"name": "shot", "mesh": 0}],
            "materials": [material],
            "meshes": [{"primitives": [{"attributes": attributes, "indices": 3, "material": 0}]}],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": count, "type": "VEC3", "min": low, "max": high},
                {"bufferView": 1, "componentType": 5126, "count": count, "type": "VEC3"},
                {"bufferView": 2, "componentType": 5121, "normalized": True, "count": count, "type": "VEC4"},
                {"bufferView": 3, "componentType": 5123, "count": len(self.corners), "type": "SCALAR"},
            ],
            "bufferViews": views, "buffers": [{"byteLength": len(data)}],
        }
        text = json.dumps(gltf, separators=(",", ":")).encode()
        text += b" " * (-len(text) % 4)
        with open(path, "wb") as file:
            file.write(struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(data)))
            file.write(struct.pack("<II", len(text), 0x4E4F534A) + text + struct.pack("<II", len(data), 0x004E4942) + data)


def linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def color(text):
    return [int(text[n:n + 2], 16) / 255 for n in (0, 2, 4)]


# The tip is at the middle of the world, so that it is where the arrow has hit.
arrow = Shape()
steel, dark, wood, cord, red, white = map(color, ("c9d2dc", "7f8894", "a8703c", "e9dcc0", "d8432f", "f3ead9"))
arrow.turned([(0, 0, steel), (0.10, 0.026, dark), (0.105, 0.012, dark), (0.14, 0.012, wood), (0.14, 0.0095, wood),
              (0.70, 0.0095, cord), (0.72, 0.0115, wood), (0.75, 0.0095, wood), (0.75, 0, wood)], 6)
for side in range(3):
    turn = math.pi / 2 + 2 * math.pi * side / 3
    x, y = math.cos(turn), math.sin(turn)
    out = lambda r, z: (x * r, y * r, z)
    paint = red if side == 0 else white
    arrow.plate([out(0.008, 0.52), out(0.05, 0.58), out(0.052, 0.70), out(0.008, 0.68)], (-y, x, 0), paint)
arrow.write(sys.argv[1] + "/shot-arrow.glb", 0.6)

grenade = Shape()
green, light, black, brass = map(color, ("4f6b3a", "68894b", "2b2f33", "d9a441"))
rings = [(-0.085, 0.0), (-0.08, 0.03), (-0.06, 0.055), (-0.03, 0.072), (0.0, 0.078), (0.03, 0.072), (0.06, 0.055), (0.075, 0.035)]
grenade.turned([(z, r, light if n in (2, 4) else green) for n, (z, r) in enumerate(rings)] +
               [(0.075, 0.028, black), (0.115, 0.028, brass), (0.115, 0.018, brass), (0.13, 0.018, brass), (0.13, 0, brass)], 10)
grenade.plate([(0.0, 0.03, 0.115), (0.0, 0.095, 0.10), (0.0, 0.10, 0.0), (0.0, 0.085, 0.0), (0.0, 0.075, 0.075)], (1, 0, 0), black)
grenade.write(sys.argv[1] + "/shot-grenade.glb", 0.55)

rocket = Shape()
nose, body, band = map(color, ("d8432f", "dfe3e6", "3b4148"))
rocket.turned([(0, 0, nose), (0.03, 0.022, nose), (0.08, 0.04, nose), (0.14, 0.05, band), (0.17, 0.05, body), (0.40, 0.05, band),
               (0.43, 0.05, band), (0.47, 0.034, band), (0.47, 0, band)], 10)
for side in range(4):
    turn = math.pi / 4 + math.pi * side / 2
    x, y = math.cos(turn), math.sin(turn)
    out = lambda r, z: (x * r, y * r, z)
    rocket.plate([out(0.045, 0.30), out(0.11, 0.42), out(0.11, 0.48), out(0.045, 0.43)], (-y, x, 0), nose)
rocket.write(sys.argv[1] + "/shot-rocket.glb", 0.45)
