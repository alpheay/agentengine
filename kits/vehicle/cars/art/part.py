"""Prepares the cars of Kenney's Car Kit for `tidy`: turns them round, so that they look to -Z, and makes each wheel a
part of its own beside `body`. The turn is in the vertices themselves, because `mesh.model.part` shows a part as it is,
without what lies above it in the file.

    python3 -I part.py OUT.glb CAR.glb [NAME=OTHER.glb:NODE ..]

`NAME=OTHER.glb:NODE` takes one more part from another file with the same picture."""
import array, json, os, struct, sys

WHEELS = "wheel-front-left", "wheel-front-right", "wheel-back-left", "wheel-back-right"
FLOAT, SIZE = 5126, {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


def read(path):
    data = open(path, "rb").read()
    length = struct.unpack("<I", data[12:16])[0]
    tree = json.loads(data[20:20 + length])
    return tree, data[28 + length:], os.path.dirname(path)


def numbers(file, index):
    tree, data, _ = file
    a = tree["accessors"][index]
    view = tree["bufferViews"][a["bufferView"]]
    code = {5126: "f", 5123: "H", 5125: "I", 5121: "B"}[a["componentType"]]
    start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    assert "byteStride" not in view or view["byteStride"] == SIZE[a["type"]] * array.array(code).itemsize
    out = array.array(code)
    out.frombytes(data[start:start + a["count"] * SIZE[a["type"]] * out.itemsize])
    return out


class Out:
    def __init__(self):
        self.data, self.views, self.accessors = bytearray(), [], []

    def add(self, values, kind, target):
        while len(self.data) % 4:
            self.data.append(0)
        self.views.append({"buffer": 0, "byteOffset": len(self.data), "byteLength": len(values) * values.itemsize,
                           "target": target})
        self.data += values.tobytes()
        n = SIZE[kind]
        a = {"bufferView": len(self.views) - 1, "componentType": {"f": 5126, "H": 5123, "I": 5125, "B": 5121}[values.typecode],
             "count": len(values) // n, "type": kind}
        if kind == "VEC3":
            a["min"], a["max"] = [min(values[i::n]) for i in range(n)], [max(values[i::n]) for i in range(n)]
        self.accessors.append(a)
        return len(self.accessors) - 1


def shape(file, node, out, move):
    """The triangles of a node, moved and turned by half a circle."""
    done = []
    for old in file[0]["meshes"][node["mesh"]]["primitives"]:
        place, normal = numbers(file, old["attributes"]["POSITION"]), numbers(file, old["attributes"]["NORMAL"])
        for at in range(0, len(place), 3):
            for axis, turn in enumerate((-1, 1, -1)):
                place[at + axis] = (place[at + axis] + move[axis]) * turn
                normal[at + axis] *= turn
        done.append({"attributes": {"POSITION": out.add(place, "VEC3", 34962), "NORMAL": out.add(normal, "VEC3", 34962),
                                    "TEXCOORD_0": out.add(numbers(file, old["attributes"]["TEXCOORD_0"]), "VEC2", 34962)},
                     "indices": out.add(numbers(file, old["indices"]), "SCALAR", 34963), "material": 0})
    return done


def below(tree, index, move):
    """A node and all in it but the wheels, with its place."""
    node = tree["nodes"][index]
    assert "scale" not in node and "rotation" not in node, node
    move = [a + b for a, b in zip(move, node.get("translation", (0, 0, 0)))]
    yield node, move
    for child in node.get("children", []):
        if tree["nodes"][child]["name"] not in WHEELS:
            yield from below(tree, child, move)


def main(target, car, *more):
    file = read(car)
    tree, out, parts = file[0], Out(), {}
    named = {node["name"]: i for i, node in enumerate(tree["nodes"])}
    inside = {child for node in tree["nodes"] for child in node.get("children", [])}
    drop = {item[1:] for item in more if item.startswith("-")}
    body = next(i for i, node in enumerate(tree["nodes"]) if i not in inside and node["name"] not in WHEELS)
    whole = [(node, move) for node, move in below(tree, body, [0, 0, 0]) if node["name"] not in drop]
    parts["body"] = [p for node, move in whole for p in shape(file, node, out, move)], [0, 0, 0]
    for wheel in WHEELS:
        node = tree["nodes"][named[wheel]]
        parts[wheel] = shape(file, node, out, [0, 0, 0]), node["translation"]
    for item in more:
        if item.startswith("-"):
            continue
        name, source = item.split("=", 1)
        path, node = source.rsplit(":", 1)
        other = read(path)
        node = next(n for n in other[0]["nodes"] if n["name"] == node)
        parts[name] = shape(other, node, out, node.get("translation", [0, 0, 0])), [0, 0, 0]

    picture = open(os.path.join(file[2], tree["images"][0]["uri"]), "rb").read()
    while len(out.data) % 4:
        out.data.append(0)
    out.views.append({"buffer": 0, "byteOffset": len(out.data), "byteLength": len(picture)})
    out.data += picture
    x = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": list(range(len(parts)))}],
         "nodes": [{"name": name, "mesh": i, "translation": [-at[0], at[1], -at[2]]}
                   for i, (name, (_, at)) in enumerate(parts.items())],
         "meshes": [{"name": name, "primitives": made} for name, (made, _) in parts.items()],
         "materials": [{"name": "paint", "doubleSided": True, "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0,
                                                                                    "roughnessFactor": 0.5}}],
         "textures": [{"source": 0, "sampler": 0}], "samplers": [{"magFilter": 9729, "minFilter": 9729}],
         "images": [{"name": "paint", "mimeType": "image/png", "bufferView": len(out.views) - 1}],
         "accessors": out.accessors, "bufferViews": out.views, "buffers": [{"byteLength": len(out.data)}]}
    text = json.dumps(x).encode()
    text += b" " * (-len(text) % 4)
    out.data += b"\0" * (-len(out.data) % 4)
    with open(target, "wb") as f:
        f.write(struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(out.data)))
        f.write(struct.pack("<I4s", len(text), b"JSON") + text)
        f.write(struct.pack("<I4s", len(out.data), b"BIN\0") + out.data)


main(*sys.argv[1:])
