"""Reads .gltf and .glb files, and writes .glb files. Nothing but the standard library of Python 3."""
import base64
import json
import math
import struct


# Vectors are tuples, and turns are quaternions (x, y, z, w).
def add(a, b): return (a[0] + b[0], a[1] + b[1], a[2] + b[2])
def sub(a, b): return (a[0] - b[0], a[1] - b[1], a[2] - b[2])
def by(a, k): return (a[0] * k, a[1] * k, a[2] * k)
def dot(a, b): return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
def cross(a, b): return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])
def length(a): return math.sqrt(dot(a, a))
def unit(a, other=(0.0, 1.0, 0.0)):
    n = length(a)
    return by(a, 1 / n) if n > 1e-9 else other
def mix(a, b, t): return tuple(x + (y - x) * t for x, y in zip(a, b))
def smooth(low, high, x):
    t = min(1.0, max(0.0, (x - low) / (high - low)))
    return t * t * (3 - 2 * t)


ONE = (0.0, 0.0, 0.0, 1.0)
def mul(a, b):
    ax, ay, az, aw = a
    bx, by_, bz, bw = b
    return (aw * bx + ax * bw + ay * bz - az * by_, aw * by_ - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by_ - ay * bx + az * bw, aw * bw - ax * bx - ay * by_ - az * bz)
def back(q): return (-q[0], -q[1], -q[2], q[3])
def turn(q, v):
    u = (q[0], q[1], q[2])
    t = by(cross(u, v), 2)
    return add(add(v, by(t, q[3])), cross(u, t))
def normal(q):
    n = math.sqrt(sum(x * x for x in q)) or 1.0
    return tuple(x / n for x in q)
def about(axis, degrees):
    a = math.radians(degrees) / 2
    axis = by(unit(axis), math.sin(a))
    return (*axis, math.cos(a))
def between(a, b):
    """The shortest turn from one direction to another."""
    a, b = unit(a), unit(b)
    c = cross(a, b)
    return normal((*c, 1 + dot(a, b)))
def slerp(a, b, t):
    d = sum(x * y for x, y in zip(a, b))
    if d < 0:
        b, d = tuple(-x for x in b), -d
    if d > 0.9995:
        return normal(mix(a, b, t))
    w = math.acos(min(1.0, d))
    return normal(tuple((x * math.sin((1 - t) * w) + y * math.sin(t * w)) / math.sin(w) for x, y in zip(a, b)))


# Places are (rows of a 3 x 3 matrix, origin).
def of_quat(q, at, scale=(1.0, 1.0, 1.0)):
    columns = [by(turn(q, axis), s) for axis, s in zip(((1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)), scale)]
    return tuple(zip(*columns)), at
def of_columns(m): return tuple((m[r], m[4 + r], m[8 + r]) for r in range(3)), (m[12], m[13], m[14])
def put(m, v): return add((dot(m[0][0], v), dot(m[0][1], v), dot(m[0][2], v)), m[1])
def join(a, b):
    columns = list(zip(*b[0]))
    return tuple(tuple(dot(row, c) for c in columns) for row in a[0]), put(a, b[1])
def inverse(m):
    (a, b, c), at = m
    x, y, z = cross(b, c), cross(c, a), cross(a, b)
    d = dot(a, x)
    rows = tuple(zip(by(x, 1 / d), by(y, 1 / d), by(z, 1 / d)))
    rows = tuple(tuple(r) for r in rows)
    return rows, by(tuple(dot(r, at) for r in rows), -1)
def quat_of(rows):
    x, y, z = (unit(c) for c in zip(*rows))
    m = tuple(zip(x, y, z))
    t = m[0][0] + m[1][1] + m[2][2]
    if t > 0:
        s = math.sqrt(t + 1) * 2
        q = ((m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, s / 4)
    else:
        i = max(range(3), key=lambda i: m[i][i])
        j, k = (i + 1) % 3, (i + 2) % 3
        s = math.sqrt(1 + m[i][i] - m[j][j] - m[k][k]) * 2
        q = [0.0] * 4
        q[i], q[j], q[k], q[3] = s / 4, (m[j][i] + m[i][j]) / s, (m[k][i] + m[i][k]) / s, (m[k][j] - m[j][k]) / s
    return normal(q)


class File:
    """What a model of an artist has in it."""
    SIZES = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
    PARTS = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}

    def __init__(self, path):
        data = open(path, "rb").read()
        if data[:4] == b"glTF":
            size = struct.unpack("<I", data[12:16])[0]
            self.json = json.loads(data[20:20 + size])
            start = 20 + size
            count = struct.unpack("<I", data[start:start + 4])[0]
            self.buffers = [data[start + 8:start + 8 + count]]
        else:
            self.json = json.loads(data)
            self.buffers = [base64.b64decode(b["uri"].split(",", 1)[1]) for b in self.json["buffers"]]
        self.nodes = self.json["nodes"]
        self.parents = {c: i for i, n in enumerate(self.nodes) for c in n.get("children", [])}
        self.names = {n.get("name"): i for i, n in enumerate(self.nodes)}

    def read(self, index):
        a = self.json["accessors"][index]
        view = self.json["bufferViews"][a["bufferView"]]
        code, parts = self.SIZES[a["componentType"]], self.PARTS[a["type"]]
        one = struct.Struct("<" + code * parts)
        step = view.get("byteStride") or one.size
        start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
        data = self.buffers[view["buffer"]]
        rows = [one.unpack_from(data, start + i * step) for i in range(a["count"])]
        if a.get("normalized"):
            most = {"b": 127, "B": 255, "h": 32767, "H": 65535}[code]
            rows = [tuple(max(-1.0, x / most) for x in r) for r in rows]
        return [r[0] for r in rows] if parts == 1 else rows

    def clip(self, name):
        """How long it is, and what moves each node: {node: {path: (times, values, step)}}."""
        animation = next(a for a in self.json["animations"] if a["name"] == name)
        ways, end = {}, 0.0
        for channel in animation["channels"]:
            sampler = animation["samplers"][channel["sampler"]]
            times, values = self.read(sampler["input"]), self.read(sampler["output"])
            kind = sampler.get("interpolation", "LINEAR")
            path = channel["target"]["path"]
            if path == "weights":
                parts = len(values) // len(times)
                values = [tuple(values[i:i + parts]) for i in range(0, len(values), parts)]
            if kind == "CUBICSPLINE":
                values = values[1::3]
            ways.setdefault(channel["target"]["node"], {})[path] = (times, values, kind == "STEP")
            end = max(end, times[-1])
        return end, ways

    @staticmethod
    def at(way, time, is_turn):
        times, values, stairs = way
        if time <= times[0]:
            return values[0]
        for i in range(len(times) - 1):
            if time < times[i + 1]:
                t = 0.0 if stairs else (time - times[i]) / (times[i + 1] - times[i])
                return (slerp if is_turn else mix)(values[i], values[i + 1], t)
        return values[-1]

    def places(self, ways=None, time=0.0):
        """Where each node is in the model."""
        out = {}

        def place(i):
            if i in out:
                return out[i]
            node, way = self.nodes[i], (ways or {}).get(i, {})
            if "matrix" in node:
                own = of_columns(node["matrix"])
            else:
                own = of_quat(
                    self.at(way["rotation"], time, True) if "rotation" in way else node.get("rotation", ONE),
                    self.at(way["translation"], time, False) if "translation" in way else tuple(node.get("translation", (0.0, 0.0, 0.0))),
                    self.at(way["scale"], time, False) if "scale" in way else node.get("scale", (1.0, 1.0, 1.0)))
            above = self.parents.get(i)
            out[i] = own if above is None else join(place(above), own)
            return out[i]

        for i in range(len(self.nodes)):
            place(i)
        return out


class Writer:
    """A .glb file, piece by piece."""

    def __init__(self):
        self.json = {"asset": {"version": "2.0", "generator": "creature.py"}, "accessors": [], "bufferViews": []}
        self.data = bytearray()

    def bytes(self, data):
        while len(self.data) % 4:
            self.data.append(0)
        self.json["bufferViews"].append({"buffer": 0, "byteOffset": len(self.data), "byteLength": len(data)})
        self.data += data
        return len(self.json["bufferViews"]) - 1

    def numbers(self, rows, code="f", kind=None, normalized=False, bounds=False):
        flat = not isinstance(rows[0], (tuple, list))
        parts = 1 if flat else len(rows[0])
        kind = kind or {1: "SCALAR", 2: "VEC2", 3: "VEC3", 4: "VEC4", 16: "MAT4"}[parts]
        values = rows if flat else [x for r in rows for x in r]
        component = {v: k for k, v in File.SIZES.items()}[code]
        one = {"bufferView": self.bytes(struct.pack(f"<{len(values)}{code}", *values)), "componentType": component,
               "count": len(rows), "type": kind}
        if normalized:
            one["normalized"] = True
        if bounds:
            columns = [rows] if flat else list(zip(*rows))
            one["min"], one["max"] = [min(c) for c in columns], [max(c) for c in columns]
        self.json["accessors"].append(one)
        return len(self.json["accessors"]) - 1

    def save(self, path):
        while len(self.data) % 4:
            self.data.append(0)
        self.json["buffers"] = [{"byteLength": len(self.data)}]
        text = json.dumps(self.json, separators=(",", ":")).encode()
        text += b" " * (-len(text) % 4)
        size = 12 + 8 + len(text) + 8 + len(self.data)
        with open(path, "wb") as f:
            f.write(b"glTF" + struct.pack("<II", 2, size) + struct.pack("<I", len(text)) + b"JSON" + text)
            f.write(struct.pack("<I", len(self.data)) + b"BIN\0" + self.data)
