"""Reads skeletons and clips from glb files, changes them, and writes them. Needs numpy.

Quaternions are x y z w. All arrays have the moments first and the bones second."""
import json
import struct
import numpy as np

NUMBERS = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
RATE = 60


# --- Turns

def mul(a, b):
    a, b = np.broadcast_arrays(np.asarray(a, float), np.asarray(b, float))
    (ax, ay, az, aw), (bx, by, bz, bw) = np.moveaxis(a, -1, 0), np.moveaxis(b, -1, 0)
    return np.stack([aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx,
                     aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz], -1)


def back(q):
    return np.asarray(q, float) * np.array([-1, -1, -1, 1.0])


def turn(q, v):
    q, v = np.asarray(q, float), np.asarray(v, float)
    t = 2 * np.cross(q[..., :3], v)
    return v + q[..., 3:] * t + np.cross(q[..., :3], t)


def unit(v):
    v = np.asarray(v, float)
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)


def about(axis, degrees):
    half = np.radians(np.asarray(degrees, float))[..., None] / 2
    axis = np.broadcast_to(unit(axis), half.shape[:-1] + (3,))
    return np.concatenate([axis * np.sin(half), np.cos(half)], -1)


def euler(x=0, y=0, z=0):
    """Degrees: first about z, then x, then y. Positive x bows ahead, positive y looks to the left, z leans to the
    right."""
    x, y, z = np.broadcast_arrays(*(np.asarray(n, float) for n in (x, y, z)))
    return mul(about([0, 1, 0], y), mul(about([1, 0, 0], x), about([0, 0, 1], z)))


def between(a, b):
    """The shortest turn from one direction to another."""
    a, b = np.broadcast_arrays(unit(a), unit(b))
    return unit(np.concatenate([np.cross(a, b), np.maximum(1 + np.sum(a * b, -1, keepdims=True), 1e-9)], -1))


def mix(a, b, part):
    """Part of the way between two turns, the shorter way round."""
    a, b = np.broadcast_arrays(np.asarray(a, float), np.asarray(b, float))
    part = np.asarray(part, float)
    part = part.reshape(part.shape + (1,) * (a.ndim - part.ndim))
    dot = np.sum(a * b, -1, keepdims=True)
    b, dot = np.where(dot < 0, -b, b), np.clip(np.abs(dot), 0, 1)
    angle = np.arccos(dot)
    sin = np.sin(angle)
    near = sin < 1e-5
    first = np.where(near, 1 - part, np.sin((1 - part) * angle) / np.where(near, 1, sin))
    second = np.where(near, part, np.sin(part * angle) / np.where(near, 1, sin))
    return unit(first * a + second * b)


def smooth(x):
    x = np.clip(x, 0, 1)
    return x * x * (3 - 2 * x)


def curve(times, at):
    """A soft line through (time, value) pairs that never swings over them. A value can be a list."""
    t, v = np.array([k[0] for k in times], float), np.array([k[1] for k in times], float)
    v = v.reshape(len(t), -1)
    at = np.clip(np.asarray(at, float), t[0], t[-1])
    if len(t) == 1:
        out = np.repeat(v, at.size, 0)
    else:
        h = np.diff(t)
        d = np.diff(v, axis=0) / h[:, None]
        m = np.zeros_like(v)
        for i in range(1, len(t) - 1):
            a, b = d[i - 1], d[i]
            w1, w2 = 2 * h[i] + h[i - 1], h[i] + 2 * h[i - 1]
            same = a * b > 0
            m[i] = np.where(same, (w1 + w2) / np.where(same, w1 / np.where(a == 0, 1, a) + w2 / np.where(b == 0, 1, b),
                                                       1), 0)
        i = np.clip(np.searchsorted(t, at, "right") - 1, 0, len(h) - 1)
        x, k = ((at - t[i]) / h[i])[:, None], h[i][:, None]
        out = ((1 + 2 * x) * (1 - x) ** 2 * v[i] + x * (1 - x) ** 2 * k * m[i]
               + x * x * (3 - 2 * x) * v[i + 1] + x * x * (x - 1) * k * m[i + 1])
    return out[:, 0] if np.ndim(times[0][1]) == 0 else out


# --- Files

def read(path):
    data = open(path, "rb").read()
    size = struct.unpack("<I", data[12:16])[0]
    at = 20 + size
    return json.loads(data[20:at]), data[at + 8:] if at < len(data) else b""


def numbers(file, data, index):
    own = file["accessors"][index]
    view = file["bufferViews"][own["bufferView"]]
    kind, width = NUMBERS[own["componentType"]], WIDTH[own["type"]]
    at = view.get("byteOffset", 0) + own.get("byteOffset", 0)
    size = np.dtype(kind).itemsize * width
    step = view.get("byteStride", size)
    if step == size:
        out = np.frombuffer(data, kind, own["count"] * width, at).reshape(-1, width).astype(float)
    else:
        out = np.stack([np.frombuffer(data, kind, width, at + i * step) for i in range(own["count"])]).astype(float)
    return np.maximum(out / np.iinfo(kind).max, -1) if own.get("normalized") else out


class Rig:
    """The bones of a file, parents first."""

    def __init__(self, path):
        self.file, self.data = read(path)
        nodes = self.file["nodes"]
        above = {child: i for i, node in enumerate(nodes) for child in node.get("children", [])}
        self.nodes = []

        def add(i):
            if "mesh" not in nodes[i]:
                self.nodes.append(i)
            for child in nodes[i].get("children", []):
                add(child)
        for root in self.file["scenes"][self.file.get("scene", 0)]["nodes"]:
            add(root)
        self.names = [nodes[i].get("name", str(i)) for i in self.nodes]
        self.at = {name: i for i, name in enumerate(self.names)}
        self.parent = [self.nodes.index(above[i]) if above.get(i) in self.nodes else -1 for i in self.nodes]
        self.turns = np.array([nodes[i].get("rotation", [0, 0, 0, 1]) for i in self.nodes], float)
        self.places = np.array([nodes[i].get("translation", [0, 0, 0]) for i in self.nodes], float)
        self.clips = {clip["name"]: clip for clip in self.file.get("animations", [])}

    def add(self, path):
        """The clips of another file with the same bones."""
        other = Rig(path)
        for name in other.clips:
            self.clips.setdefault(name, (other, name))
        return self

    def world(self, turns, places):
        """Turns and places of all bones in the space of the model."""
        w, p = np.zeros_like(turns), np.zeros_like(places)
        for i, above in enumerate(self.parent):
            if above < 0:
                w[:, i], p[:, i] = turns[:, i], places[:, i]
            else:
                w[:, i] = mul(w[:, above], turns[:, i])
                p[:, i] = p[:, above] + turn(w[:, above], places[:, i])
        return w, p

    def clip(self, name, rate=RATE):
        own = self.clips[name]
        if isinstance(own, tuple):
            other, name = own
            clip = other.clip(name, rate)
            order = [other.at[bone] if bone in other.at else -1 for bone in self.names]
            turns, places = clip.turns[:, order], clip.places[:, order]
            for i in (i for i, k in enumerate(order) if k < 0):
                turns[:, i], places[:, i] = self.turns[i], self.places[i]
            return Clip(self, turns, places, clip.length)
        length = max((self.file["accessors"][s["input"]]["max"][0] for s in own["samplers"]), default=0.0) or 1 / rate
        times = np.linspace(0, length, max(2, round(length * rate) + 1))
        turns, places = (np.repeat(rest[None], len(times), 0) for rest in (self.turns, self.places))
        for channel in own["channels"]:
            node, path = channel["target"].get("node"), channel["target"]["path"]
            if node not in self.nodes or path not in ("rotation", "translation"):
                continue
            sampler = own["samplers"][channel["sampler"]]
            t = numbers(self.file, self.data, sampler["input"])[:, 0]
            v = numbers(self.file, self.data, sampler["output"])
            if sampler.get("interpolation") == "CUBICSPLINE":
                v = v.reshape(len(t), 3, -1)[:, 1]
            a = np.clip(np.searchsorted(t, times, "right") - 1, 0, len(t) - 1)
            b = np.minimum(a + 1, len(t) - 1)
            part = np.where(b > a, (times - t[a]) / np.where(b > a, t[b] - t[a], 1), 0).clip(0, 1)
            if sampler.get("interpolation") == "STEP":
                part *= 0
            bone = self.nodes.index(node)
            if path == "rotation":
                turns[:, bone] = mix(v[a], v[b], part)
            else:
                places[:, bone] = v[a] + (v[b] - v[a]) * part[:, None]
        return Clip(self, turns, places, length)

    def rest(self, moments=1, length=1.0):
        turns, places = (np.repeat(rest[None], moments, 0) for rest in (self.turns, self.places))
        return Clip(self, turns, places, length)


class Clip:
    """What the bones do in even steps: turns and places in the space of the bone above."""

    def __init__(self, rig, turns, places, length):
        self.rig, self.turns, self.places, self.length = rig, turns.copy(), places.copy(), float(length)

    def copy(self):
        return Clip(self.rig, self.turns, self.places, self.length)

    @property
    def times(self):
        return np.linspace(0, self.length, len(self.turns))

    def at(self, times):
        """Moments in seconds of this clip, as a clip."""
        n = len(self.turns) - 1
        x = np.clip(np.asarray(times, float) / self.length * n, 0, n)
        a = np.minimum(x.astype(int), n - 1)
        part = x - a
        turns = mix(self.turns[a], self.turns[a + 1], part[:, None])
        places = self.places[a] + (self.places[a + 1] - self.places[a]) * part[:, None, None]
        return turns, places

    def when(self, keys):
        """The clip with other times: (new second, old second) pairs, soft between them. Old ones can go backwards."""
        length = keys[-1][0]
        times = np.linspace(0, length, max(2, round(length * RATE) + 1))
        return Clip(self.rig, *self.at(curve(keys, times)), length)

    def straight(self, a, b, length=None):
        """The clip from one second to another, faster or slower if a length is given."""
        length = length or b - a
        times = np.linspace(0, length, max(2, round(length * RATE) + 1))
        return Clip(self.rig, *self.at(a + (b - a) * times / length), length)

    def reversed(self):
        return Clip(self.rig, self.turns[::-1], self.places[::-1], self.length)

    def mixed(self, other, part, bones=None):
        """`part` of another clip with as many moments, a number or one for each moment."""
        out = self.copy()
        part = np.broadcast_to(np.asarray(part, float), (len(self.turns),))
        which = [self.rig.at[bone] for bone in bones] if bones else range(len(self.rig.names))
        for i in which:
            out.turns[:, i] = mix(self.turns[:, i], other.turns[:, i], part)
            out.places[:, i] += (other.places[:, i] - self.places[:, i]) * part[:, None]
        return out

    def world(self):
        return World(self)


class World:
    """The same clip as turns in the space of the model, where one bone can be changed without those below it."""

    def __init__(self, clip):
        self.rig, self.length = clip.rig, clip.length
        self.places = clip.places.copy()
        self.w, self.p = clip.rig.world(clip.turns, clip.places)

    @property
    def times(self):
        return np.linspace(0, self.length, len(self.w))

    def bone(self, name):
        return self.p[:, self.rig.at[name]]

    def heading(self, name):
        return self.w[:, self.rig.at[name]]

    def settle(self):
        """Compute the places again after turns have changed."""
        for i, above in enumerate(self.rig.parent):
            self.p[:, i] = self.places[:, i] if above < 0 else self.p[:,
                                                                      above] + turn(self.w[:, above], self.places[:, i])
        return self

    def below(self, name):
        top, out = self.rig.at[name], []
        for i in range(len(self.rig.names)):
            k = i
            while k >= 0 and k != top:
                k = self.rig.parent[k]
            if k == top:
                out.append(i)
        return out

    def swing(self, name, by):
        """Turn a bone and all below it in the space of the model."""
        for i in self.below(name):
            self.w[:, i] = mul(by, self.w[:, i])
        return self.settle()

    def move(self, by, name="hips"):
        """Move a bone and all below it."""
        i = self.rig.at[name]
        above = self.rig.parent[i]
        self.places[:, i] += turn(back(self.w[:, above]), np.broadcast_to(np.asarray(by, float), self.p[:, i].shape))
        return self.settle()

    def limb(self, bones, target, bend=None, part=1.0):
        """Bring the third of three bones to a place by turning the two above it. `bend` is where the knee points."""
        a, b, c = (self.rig.at[bone] for bone in bones)
        pa, pb, pc = self.p[:, a], self.p[:, b], self.p[:, c]
        target = pc + (np.asarray(target, float) - pc) * np.reshape(part, (-1, 1))
        la, lb = np.linalg.norm(pb - pa, axis=1), np.linalg.norm(pc - pb, axis=1)
        way = target - pa
        far = np.clip(np.linalg.norm(way, axis=1), abs(la - lb) + 1e-3, (la + lb) * 0.999)
        way = unit(way)
        pole = (pb - pa) if bend is None else np.broadcast_to(np.asarray(bend, float), pa.shape)
        pole = unit(pole - way * np.sum(pole * way, 1, keepdims=True))
        cos = np.clip((la ** 2 + far ** 2 - lb ** 2) / (2 * la * far), -1, 1)[:, None]
        knee = pa + (way * cos + pole * np.sqrt(1 - cos ** 2)) * la[:, None]
        end = pa + way * far[:, None]
        first = between(pb - pa, knee - pa)
        self.w[:, a] = mul(first, self.w[:, a])
        middle = mul(first, self.w[:, b])
        now = turn(first, pc - pb)
        self.w[:, b] = mul(between(now, end - knee), middle)
        return self.settle()

    def clip(self):
        turns = np.zeros_like(self.w)
        for i, above in enumerate(self.rig.parent):
            turns[:, i] = self.w[:, i] if above < 0 else mul(back(self.w[:, above]), self.w[:, i])
        return Clip(self.rig, unit(turns), self.places, self.length)


def write(path, rig, clips):
    """All clips by their names into one file with the bones of `rig`."""
    data = bytearray()
    file = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [i for i,
                                                                           p in enumerate(rig.parent) if p < 0]}],
            "nodes": [], "accessors": [], "bufferViews": [], "animations": []}
    for i, name in enumerate(rig.names):
        below = [k for k, p in enumerate(rig.parent) if p == i]
        file["nodes"].append({"name": name, "translation": rig.places[i].tolist(), "rotation": rig.turns[i].tolist(),
                              **({"children": below} if below else {})})

    def put(values, kind):
        values = np.asarray(values, np.float32)
        file["bufferViews"].append({"buffer": 0, "byteOffset": len(data), "byteLength": values.nbytes})
        data.extend(values.tobytes())
        file["accessors"].append({"bufferView": len(file["bufferViews"]) - 1, "componentType": 5126,
                                  "count": len(values),
                                  "type": kind, **({"min": [float(values.min())],
                                                    "max": [float(values.max())]} if kind == "SCALAR" else {})})
        return len(file["accessors"]) - 1
    for name, clip in clips.items():
        times = put(clip.times, "SCALAR")
        own = {"name": name, "channels": [], "samplers": []}
        for i in range(len(rig.names)):
            turns = clip.turns[:, i].copy()
            for k in range(1, len(turns)):
                if np.dot(turns[k], turns[k - 1]) < 0:
                    turns[k] = -turns[k]
            for path_, kind, values, rest in (("rotation", "VEC4", turns, rig.turns[i]),
                                              ("translation", "VEC3", clip.places[:, i], rig.places[i])):
                if path_ == "translation" and np.abs(values - rest).max() < 1e-5:
                    continue
                own["samplers"].append({"input": times, "output": put(values, kind), "interpolation": "LINEAR"})
                own["channels"].append({"sampler": len(own["samplers"]) - 1, "target": {"node": i, "path": path_}})
        file["animations"].append(own)
    file["buffers"] = [{"byteLength": len(data)}]
    text = json.dumps(file, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    with open(path, "wb") as out:
        out.write(struct.pack("<III", 0x46546C67, 2, 28 + len(text) + len(data))
                  + struct.pack("<II", len(text), 0x4E4F534A) + text)
        out.write(struct.pack("<II", len(data), 0x004E4942) + data)
