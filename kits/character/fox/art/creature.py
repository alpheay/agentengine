"""Makes the four-legged animals of the kits out of the "Ultimate Animated Animals" of Quaternius (CC0).

    python3 creature.py fox RAW_FOLDER OUT_FOLDER

writes OUT_FOLDER/fox.glb and OUT_FOLDER/fox.toml for the tool `tidy` of `agentengine-animation`, which makes the file
of the game out of them. What it changes:

- Rounder: soft normals instead of flat triangles, a larger head, stronger and shorter legs, shining eyes, and colors
  that get darker towards the belly. So the animals fit figures with large heads and soft edges.
- A paw belongs to its leg and not to the ground, which the engine needs for blending.
- A paw that stands goes back as fast as the ground, in every clip that walks. In the files of the artist it does not.
- New clips from the same bones: a trot, turning on the spot, walking backwards, howling, bending into a curve.

Everything is in the units of the artist until the end, looks to -Z, and stands on y = 0.
"""
import json
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gltf import *  # noqa: E402,F403
from animals import ANIMALS  # noqa: E402

X, Y, Z = (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)
SIDES = ("l", "r")


def bones_of(file):
    """New names for the bones: (new, old, the new name of the one above)."""
    list_ = [("hips", "Back", None), ("spine", "Torso", "hips"), ("spine2", "Torso2", "spine"),
             ("chest", "Torso3", "spine2")]
    above = "chest"
    for i in range(1, 9):
        if f"Neck{i}" in file.names:
            name = "neck" if i == 1 else f"neck{i}"
            list_.append((name, f"Neck{i}", above))
            above = name
    list_.append(("head", "Head", above))
    for side in SIDES:
        above = "head"
        for i in range(1, 9):
            if f"Ear{i}.{side.upper()}" in file.names:
                name = f"ear.{side}" if i == 1 else f"ear{i}.{side}"
                list_.append((name, f"Ear{i}.{side.upper()}", above))
                above = name
    above = "hips"
    for i in range(1, 12):
        if f"Tail{i}" in file.names:
            name = "tail" if i == 1 else f"tail{i}"
            list_.append((name, f"Tail{i}", above))
            above = name
    for side in SIDES:
        s = side.upper()
        list_ += [(f"haunch.{side}", f"BackShoulder.{s}", "hips"), (f"thigh.{side}", f"BackLeg.{s}", f"haunch.{side}"),
                  (f"shin.{side}", f"BackUpperLeg.{s}", f"thigh.{side}"),
                  (f"hock.{side}", f"BackLowerLeg.{s}", f"shin.{side}"),
                  (f"foot.{side}", f"IKBackLeg.{s}", f"hock.{side}"), (f"toe.{side}", f"FFB.{s}", f"foot.{side}")]
    for side in SIDES:
        s = side.upper()
        list_ += [(f"shoulder.{side}", f"FrontShoulder.{s}", "chest"),
                  (f"upper_arm.{side}", f"FrontUpperLeg.{s}", f"shoulder.{side}"),
                  (f"forearm.{side}", f"FrontLowerLeg.{s}", f"upper_arm.{side}"),
                  (f"forefoot.{side}", f"IKFrontLeg.{s}", f"forearm.{side}"),
                  (f"foretoe.{side}", f"FF.{s}", f"forefoot.{side}")]
    return list_


# Each leg from the hip down to what touches the ground.
LEGS = {f"hind.{s}": [f"thigh.{s}", f"shin.{s}", f"hock.{s}", f"foot.{s}", f"toe.{s}"] for s in SIDES}
LEGS.update({f"fore.{s}": [f"upper_arm.{s}", f"forearm.{s}", f"forefoot.{s}", f"foretoe.{s}"] for s in SIDES})


def flip(v): return (-v[0], v[1], -v[2])
def flip_turn(q): return (-q[0], q[1], -q[2], q[3])


class Frame:
    """One moment: how each bone is turned in the model compared to the skeleton at rest, how far it is from its place
    there, where the hips are, and where each foot is: its toe, and how it is turned."""

    def __init__(self, turns, shifts, hips, feet):
        self.turns, self.shifts, self.hips, self.feet = turns, shifts, hips, feet

    def copy(self):
        return Frame(dict(self.turns), dict(self.shifts), self.hips, dict(self.feet))


class Animal:
    def __init__(self, name, raw):
        self.name = name
        self.want = ANIMALS[name]
        self.file = File(os.path.join(raw, self.want["file"]))
        self.bones = [b for b in bones_of(self.file) if b[1] in self.file.names]
        self.names = [b[0] for b in self.bones]
        self.above = {b[0]: b[2] for b in self.bones}
        skin = self.file.json["skins"][0]
        inverse_binds = self.file.read(skin["inverseBindMatrices"])
        self.joints = [self.file.nodes[j]["name"] for j in skin["joints"]]
        self.binds = binds = {n: inverse(of_columns(m)) for n, m in zip(self.joints, inverse_binds)}
        self.bind_turn = {new: flip_turn(quat_of(binds[old][0])) for new, old, _ in self.bones}
        self.old = {new: flip(binds[old][1]) for new, old, _ in self.bones}
        self.legs = {leg: chain for leg, chain in LEGS.items()}
        self.shape()
        self.corners = self.surfaces()

    # The body ------------------------------------------------------------------------------------------------------

    def shape(self):
        """How the space around each bone changes, and where the bones are then."""
        want, old = self.want, self.old
        self.drop = want.get("drop", 0.0)
        maps = {name: (lambda v: v) for name in self.names}

        def around(at, k):
            return lambda v: add(at, (k[0] * (v[0] - at[0]), k[1] * (v[1] - at[1]), k[2] * (v[2] - at[2])))

        girth = want.get("girth", 1.0)
        for name in ("hips", "spine", "spine2", "chest", "haunch.l", "haunch.r", "shoulder.l", "shoulder.r"):
            maps[name] = around((0.0, old["spine2"][1], old[name][2]), (girth, girth, 1.0))
        head, ear = want.get("head", 1.0), want.get("ears", 1.0)
        on_head = around(old["head"], (head, head, head))
        maps["head"] = on_head
        necks = [name for name in self.names if name.startswith("neck")]
        for i, name in enumerate(necks):
            k = want.get("neck", 1.0)
            k = k + (head - k) * (i + 1) / (len(necks) + 1) * 0.6
            maps[name] = around(old[name], (k, k, k)) if i else around(old[name], (k, 1.0, 1.0))
        for name in self.names:
            if name.startswith("ear"):
                base = old["ear." + name[-1]]
                maps[name] = lambda v, base=base: on_head(add(base, by(sub(v, base), ear)))
            if name.startswith("tail"):
                k = want.get("tail", 1.0)
                i = self.names.index(name)
                end = old[self.names[i + 1]] if self.names[i + 1].startswith("tail") else None
                before = old[self.names[i - 1]] if name != "tail" else None
                axis = unit(sub(end, old[name]) if end else sub(old[name], before))
                maps[name] = lambda v, at=old[name], axis=axis, k=k: add(
                    add(at, by(axis, dot(sub(v, at), axis))), by(sub(sub(v, at), by(axis, dot(sub(v, at), axis))), k))
        thick, paw = want.get("legs", 1.0), want.get("paws", 1.0)
        for leg, chain in self.legs.items():
            hip = old[chain[0]]
            k = 1 - self.drop / hip[1]
            lower = lambda v, hip=hip, k=k: (v[0], hip[1] + k * (v[1] - hip[1]), v[2])
            for i, name in enumerate(chain[:-2]):
                a, b = lower(old[name]), lower(old[chain[i + 1]])
                axis = unit(sub(b, a))
                own = 1 + (thick - 1) * (0.25 if i == 0 else 0.6 if i < len(chain) - 3 else 1.0)
                maps[name] = lambda v, a=a, axis=axis, own=own, lower=lower: (
                    lambda p: add(add(a, by(axis, dot(sub(p, a), axis))),
                                  by(sub(sub(p, a), by(axis, dot(sub(p, a), axis))), own)))(lower(v))
            ankle, toe = old[chain[-2]], old[chain[-1]]
            middle = (ankle[0], 0.0, (ankle[2] + toe[2]) / 2)
            for name in chain[-2:]:
                maps[name] = lambda v, middle=middle: (
                    middle[0] + paw * (v[0] - middle[0]), self.drop + paw * v[1], middle[2] + paw * (v[2] - middle[2]))
        self.maps = maps
        new = {}
        for name in self.names:
            new[name] = maps[self.above[name] or name](old[name]) if name not in maps else maps[name](old[name])
        # A joint belongs to two bones. It is where the upper one puts it, except below a leg.
        for leg, chain in self.legs.items():
            for name in chain[:-2]:
                hip = old[chain[0]]
                k = 1 - self.drop / hip[1]
                new[name] = (old[name][0], hip[1] + k * (old[name][1] - hip[1]), old[name][2])
        for name in self.names:
            if name.startswith(("neck", "tail")) or name in ("head", "hips", "spine", "spine2", "chest"):
                new[name] = old[name]
        self.new = {name: sub(at, (0.0, self.drop, 0.0)) for name, at in new.items()}
        self.offsets = {n: sub(self.new[n], self.new[a]) if a else self.new[n] for n, a in self.above.items()}

    def on_head(self, node, v):
        """A point of a part that hangs on the head, in the space of the skin."""
        size = node.get("scale", (1.0, 1.0, 1.0))
        v = add(turn(node.get("rotation", (0.0, 0.0, 0.0, 1.0)), tuple(a * b for a, b in zip(v, size))),
                node.get("translation", (0.0, 0.0, 0.0)))
        rows, origin = self.binds["Head"]
        return add(origin, tuple(sum(row[k] * v[k] for k in range(3)) for row in rows))

    def surfaces(self):
        """The skin as {role: [corner, ..]} with (point, normal, color, joints, weights) for each corner."""
        want = self.want
        mesh = self.file.json["meshes"][0]
        known = {old: new for new, old, _ in self.bones}
        points, joints, faces, old = [], [], [], []
        place = {}
        parts = [(want["roles"][self.file.json["materials"][p["material"]]["name"]], p, None) for p in mesh["primitives"]]
        for node in self.file.nodes:
            # What is no part of the skin, such as antlers, hangs on the head.
            if "mesh" in node and "skin" not in node:
                parts += [(want["roles"][node["name"]], p, node) for p in self.file.json["meshes"][node["mesh"]]["primitives"]]
        for role, primitive, node in parts:
            read = lambda key: self.file.read(primitive["attributes"][key])
            at = read("POSITION")
            if node:
                at = [self.on_head(node, v) for v in at]
                bends, weights = [(self.joints.index("Head"),)] * len(at), [(1.0,)] * len(at)
            else:
                bends, weights = read("JOINTS_0"), read("WEIGHTS_0")
            index = self.file.read(primitive["indices"])
            own = []
            for v, j, w in zip(at, bends, weights):
                v = flip(v)
                key = tuple(round(x, 4) for x in v)
                if key not in place:
                    place[key] = len(points)
                    total = {}
                    for a, b in zip(j, w):
                        if b > 0:
                            bone = known.get(self.joints[a], "hips")
                            total[bone] = total.get(bone, 0.0) + b
                    all_ = sum(total.values())
                    total = {bone: b / all_ for bone, b in total.items()}
                    if role == "hair" and v[2] < self.old["head"][2] + 0.1 and v[1] > self.old["head"][1]:
                        total = {"head": 1.0}
                    new = (0.0, 0.0, 0.0)
                    moved = want["move"](role, v) if "move" in want else v
                    for bone, b in total.items():
                        new = add(new, by(self.maps[bone](moved), b))
                    points.append(sub(new, (0.0, self.drop, 0.0)))
                    old.append(v)
                    joints.append(sorted(total.items(), key=lambda x: -x[1])[:4])
                own.append(place[key])
            triangles = [tuple(own[index[i + k]] for k in range(3)) for i in range(0, len(index), 3)]
            for i, corners in enumerate(triangles):
                if len(set(corners)) < 3:
                    continue
                # Two triangles that are one square of the artist get the same color.
                other = triangles[i ^ 1] if (i ^ 1) < len(triangles) else corners
                square = set(corners) | set(other) if len(set(corners) & set(other)) == 2 else set(corners)
                middle = tuple(sum(old[v][k] for v in square) / len(square) for k in range(3))
                faces.append((role(middle) if callable(role) else role, corners))
        # Artists forget points between two faces of the same plane. They do no harm here.
        flat = []
        for role, (a, b, c) in faces:
            n = cross(sub(points[b], points[a]), sub(points[c], points[a]))
            flat.append((unit(n, Y), length(n)))
        around = {}
        for i, (_, corners) in enumerate(faces):
            for v in corners:
                around.setdefault(v, []).append(i)
        limit = math.cos(math.radians(want.get("crease", 60)))
        soft = want.get("soft", 1.0)
        out = {}
        for i, (role, corners) in enumerate(faces):
            if role == "eyes":
                continue
            for v in corners:
                n = (0.0, 0.0, 0.0)
                for other in around[v]:
                    if dot(flat[other][0], flat[i][0]) >= limit:
                        n = add(n, by(flat[other][0], flat[other][1]))
                n = unit(mix(flat[i][0], unit(n, flat[i][0]), soft), flat[i][0])
                out.setdefault(role, []).append((points[v], n, self.shade(role, points[v], n, joints[v]), joints[v]))
        self.eyes(out, [([points[v] for v in c], flat[i][0]) for i, (r, c) in enumerate(faces) if r == "eyes"])
        # What touches the ground first. Antlers and horns may go into it.
        soft = [corners for role, corners in out.items() if role not in ("antlers", "horns")]
        self.skin = list({p: (p, j) for corners in soft for p, _, _, j in corners}.values())
        return out

    def shade(self, role, at, n, joints):
        """How light a place is painted: full on the back, and darker and warmer below."""
        want = self.want
        high = max(self.new["hips"][1], self.new["chest"][1]) * 1.05
        t = 0.55 * smooth(0.0, high, at[1]) + 0.45 * (0.5 + 0.5 * n[1])
        low = want.get("shade", (0.60, 0.52, 0.50))
        color = mix(low, (1.0, 1.0, 1.0), smooth(0.05, 0.85, t))
        for paint in want.get("paint", ()):
            color = paint(self, role, at, n, dict(joints), color)
        return tuple(min(1.0, max(0.0, c)) for c in color)

    def eyes(self, out, faces):
        """Round eyes with a light in them, where the artist has painted flat ones."""
        want = self.want.get("eye")
        for side in (-1, 1):
            own = [(p, n) for p, n in faces if sum(v[0] for v in p) * side > 0]
            if not own or not want:
                continue
            all_ = [v for p, _ in own for v in p]
            at = by(tuple(map(sum, zip(*all_))), 1 / len(all_))
            n = unit(tuple(map(sum, zip(*[n for _, n in own]))))
            look, move = want.get("look", (0.0, 0.0, 0.0)), want.get("at", (0.0, 0.0, 0.0))
            n = unit(add(n, (look[0] * side, look[1], look[2])))
            at = add(at, (move[0] * side, move[1], move[2]))
            up = unit(sub(Y, by(n, dot(Y, n))))
            right = cross(up, n)
            size, tall, deep = want["size"], want.get("tall", 1.25), want.get("deep", 0.45)

            def dome(middle, r, tall, deep, color, rings=4, parts=10):
                rows = []
                for i in range(rings + 1):
                    a = math.pi / 2 * i / rings
                    rows.append([])
                    for k in range(parts):
                        b = 2 * math.pi * k / parts
                        x, y, z = math.cos(a) * math.cos(b), math.cos(a) * math.sin(b) * tall, math.sin(a) * deep
                        p = add(middle, by(add(add(by(right, x), by(up, y)), by(n, z)), r))
                        m = unit(add(add(by(right, x), by(up, y / tall ** 2)), by(n, z / deep ** 2)))
                        rows[-1].append((p, m, color, [("head", 1.0)]))
                for a, b in zip(rows, rows[1:]):
                    for k in range(parts):
                        j = (k + 1) % parts
                        for tri in ((a[k], a[j], b[j]), (a[k], b[j], b[k])):
                            if length(cross(sub(tri[1][0], tri[0][0]), sub(tri[2][0], tri[0][0]))) > 1e-9:
                                out.setdefault("eyes", []).extend(tri)

            dark = (0.012, 0.010, 0.012)
            dome(at, size, tall, deep, dark)
            if "iris" in want:
                # A ring of color, and the pupil on top.
                dome(add(at, by(n, size * 0.10)), size * 0.86, tall, deep, want["iris"])
                dome(add(at, by(n, size * 0.20)), size * 0.56, tall, deep * 1.15, dark)
            # The light comes from the same side for both.
            spot = add(at, add(add(by(up, 0.42 * size * tall), by(right, 0.25 * size)), by(n, size * deep * 0.78)))
            dome(spot, size * 0.27, 1.0, 0.5, (1.0, 1.0, 1.0), rings=2, parts=7)

    # Movement ------------------------------------------------------------------------------------------------------

    def frame(self, ways, time):
        """A moment of a clip of the artist."""
        places = self.file.places(ways, time)
        turns, at = {}, {}
        for new, old, _ in self.bones:
            rows, origin = places[self.file.names[old]]
            turns[new] = normal(mul(flip_turn(quat_of(rows)), back(self.bind_turn[new])))
            at[new] = flip(origin)
        shifts = {}
        in_leg = {name for chain in self.legs.values() for name in chain[1:]}
        for name, above in self.above.items():
            if above and name not in in_leg:
                d = sub(turn(back(turns[above]), sub(at[name], at[above])), sub(self.old[name], self.old[above]))
                shifts[name] = d if length(d) > 1e-3 else (0.0, 0.0, 0.0)
        hips = at["hips"]
        hips = (hips[0], hips[1] * self.new["hips"][1] / self.old["hips"][1], hips[2])
        feet = {}
        for leg, chain in self.legs.items():
            toe = chain[-1]
            d = sub(at[toe], self.old[toe])
            k = 1 - self.drop / self.old[chain[0]][1]
            feet[leg] = (add(self.new[toe], (d[0], d[1] * k, d[2])), turns[chain[-2]])
        return Frame(turns, shifts, hips, feet)

    def frames(self, name, begin=0.0, end=None, rate=30):
        length_, ways = self.file.clip(name)
        end = min(end or length_, length_)
        count = max(1, round((end - begin) * rate))
        return [self.frame(ways, begin + (end - begin) * i / count) for i in range(count + 1)], (end - begin) / count

    def below(self, bone):
        found = [bone]
        for name in self.names:
            if self.above[name] in found:
                found.append(name)
        return found

    def bend(self, frame, bone, q):
        """Turn a bone with all below it, in the axes of the model. Feet stay."""
        for name in self.below(bone):
            frame.turns[name] = normal(mul(q, frame.turns[name]))

    def solve(self, frame):
        """The bones of the legs so that the feet are where they should be. Returns {bone: (turn, shift)} from bone to
        bone, and where each bone is."""
        turns = dict(frame.turns)
        at = {"hips": frame.hips}
        in_leg = {name for chain in self.legs.values() for name in chain[1:]}
        for name, above in self.above.items():
            if above and name not in in_leg:
                at[name] = add(at[above], turn(turns[above], add(self.offsets[name], frame.shifts.get(name, (0.0,) * 3))))
        for leg, chain in self.legs.items():
            toe, turned = frame.feet[leg]
            upper = chain[:-2]
            offsets = [self.offsets[name] for name in chain[1:-1]]
            sizes = [length(o) for o in offsets]
            reach = sum(sizes) * 0.997
            start = at[chain[0]]
            arm = self.offsets[chain[-1]]
            ankle = sub(toe, turn(turned, arm))
            if length(sub(ankle, start)) > reach:
                # The heel comes up, as far as it must.
                best = turned
                for sign in (-1, 1):
                    q = mul(about(X, sign * 5), turned)
                    if length(sub(sub(toe, turn(q, arm)), start)) < length(sub(ankle, start)):
                        for step in range(1, 71):
                            best = normal(mul(about(X, sign * step), turned))
                            if length(sub(sub(toe, turn(best, arm)), start)) <= reach:
                                break
                turned = best
                ankle = sub(toe, turn(turned, arm))
                self.worst = max(getattr(self, "worst", 0.0), length(sub(ankle, start)) - reach)
            seed = [start]
            for name, offset in zip(upper, offsets):
                seed.append(add(seed[-1], turn(turns[name], offset)))
            points = list(seed)
            for _ in range(60):
                if length(sub(points[-1], ankle)) < 1e-5:
                    break
                points[-1] = ankle
                for i in range(len(points) - 2, -1, -1):
                    points[i] = add(points[i + 1], by(unit(sub(points[i], points[i + 1])), sizes[i]))
                points[0] = start
                for i in range(1, len(points)):
                    points[i] = add(points[i - 1], by(unit(sub(points[i], points[i - 1])), sizes[i - 1]))
            for i, name in enumerate(upper):
                q = between(sub(seed[i + 1], seed[i]), sub(points[i + 1], points[i]))
                turns[name] = normal(mul(q, turns[name]))
                at[chain[i + 1]] = points[i + 1]
            turns[chain[-2]] = turned
            at[chain[-1]] = add(at[chain[-2]], turn(turned, arm))
        out = {}
        for name, above in self.above.items():
            if above is None:
                out[name] = (turns[name], at[name])
            else:
                shift = self.offsets[name]
                if name not in in_leg:
                    shift = add(shift, frame.shifts.get(name, (0.0,) * 3))
                out[name] = (normal(mul(back(turns[above]), turns[name])), shift)
        return out, at

    def lowest(self, frame, bones=None):
        """How high the lowest point of the skin is, or of what hangs on some bones."""
        turns, at = {}, {}
        for name, (q, shift) in self.solve(frame)[0].items():
            above = self.above[name]
            turns[name] = q if above is None else mul(turns[above], q)
            at[name] = shift if above is None else add(at[above], turn(turns[above], shift))
        low = 9.0
        for point, joints in self.skin:
            if bones is None or joints[0][0] in bones:
                y = sum(w * (at[b][1] + turn(turns[b], sub(point, self.new[b]))[1]) for b, w in joints)
                low = min(low, y)
        return low

    def ground(self, leg):
        """Where the toe of a leg stands at rest."""
        return self.new[self.legs[leg][-1]]


class Clip:
    def __init__(self, frames, step, loops, events=None, pace=None):
        self.frames, self.step, self.loops = frames, step, loops
        self.events, self.pace = events or {}, pace

    @property
    def length(self):
        return (len(self.frames) - 1) * self.step


from clips import clips_of  # noqa: E402


def write(animal, clips, path):
    """The file for `tidy`. The size is right already."""
    scale = animal.want["scale"]
    out = Writer()
    j = out.json
    number = {name: i for i, name in enumerate(animal.names)}
    j["nodes"] = []
    for name in animal.names:
        node = {"name": name, "translation": list(by(animal.offsets[name], scale))}
        children = [number[c] for c in animal.names if animal.above[c] == name]
        if children:
            node["children"] = children
        j["nodes"].append(node)
    j["nodes"].append({"name": animal.name, "mesh": 0, "skin": 0})
    j["scenes"], j["scene"] = [{"nodes": [0, len(animal.names)]}], 0
    inverse_binds = [(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, *by(animal.new[n], -scale), 1) for n in animal.names]
    j["skins"] = [{"joints": list(range(len(animal.names))), "skeleton": 0,
                   "inverseBindMatrices": out.numbers(inverse_binds, kind="MAT4")}]
    j["materials"], primitives = [], []
    surfaces = animal.corners
    count = 0
    for role, look in animal.want["colors"].items():
        if role not in surfaces:
            continue
        rows, index, known = [], [], {}
        for p, n, c, joints in surfaces[role]:
            key = (tuple(round(x, 5) for x in p), tuple(round(x, 2) for x in n), tuple(round(x, 2) for x in c))
            if key not in known:
                known[key] = len(rows)
                rows.append((p, n, c, joints))
            index.append(known[key])
        count += len(index) // 3
        weights = [[w for _, w in r[3]] + [0.0] * (4 - len(r[3])) for r in rows]
        weights = [[w / sum(row) for w in row] for row in weights]
        color = [((c + 0.055) / 1.055) ** 2.4 if c > 0.04045 else c / 12.92
                 for c in (int(look["color"][i:i + 2], 16) / 255 for i in (1, 3, 5))]
        j["materials"].append({"name": role, "pbrMetallicRoughness": {
            "baseColorFactor": [*color, 1.0], "metallicFactor": 0.0, "roughnessFactor": look.get("rough", 0.85)}})
        primitives.append({"material": len(j["materials"]) - 1, "indices": out.numbers(index, "H"), "attributes": {
            "POSITION": out.numbers([by(r[0], scale) for r in rows], bounds=True),
            "NORMAL": out.numbers([r[1] for r in rows]),
            "COLOR_0": out.numbers([tuple(round(c * 255) for c in r[2]) + (255,) for r in rows], "B", normalized=True),
            "JOINTS_0": out.numbers([tuple(number[b] for b, _ in r[3]) + (0,) * (4 - len(r[3])) for r in rows], "B"),
            "WEIGHTS_0": out.numbers(weights)}})
    j["meshes"] = [{"name": animal.name, "primitives": primitives}]
    j["animations"] = []
    for name, clip in clips.items():
        times = out.numbers([i * clip.step for i in range(len(clip.frames))], bounds=True)
        poses = [animal.solve(frame)[0] for frame in clip.frames]
        if clip.loops:
            poses[-1] = poses[0]
        one = {"name": name, "samplers": [], "channels": []}
        for bone in animal.names:
            turns = [pose[bone][0] for pose in poses]
            for i in range(1, len(turns)):
                if sum(a * b for a, b in zip(turns[i], turns[i - 1])) < 0:
                    turns[i] = tuple(-x for x in turns[i])
            places = [by(pose[bone][1], scale) for pose in poses]
            for way, values in (("rotation", turns), ("translation", places)):
                one["samplers"].append({"input": times, "output": out.numbers(values), "interpolation": "LINEAR"})
                one["channels"].append({"sampler": len(one["samplers"]) - 1,
                                        "target": {"node": number[bone], "path": way}})
        j["animations"].append(one)
    out.save(path)
    return count


def main():
    name, raw, folder = sys.argv[1:4]
    animal = Animal(name, raw)
    clips = clips_of(animal)
    glb = os.path.join(folder, f"{name}.glb")
    triangles = write(animal, clips, glb)
    scale = animal.want["scale"]
    lines = [f'files = ["{glb}"]', f'out = "{os.path.join(folder, "out", name + ".glb")}"',
             "turn = 0", "ground = false", f"error = {animal.want.get('error', 1.5)}", "[events]"]
    for clip, own in clips.items():
        if own.events:
            inner = ", ".join(f"{event} = [{', '.join(f'{t:.3f}' for t in sorted(times))}]" for event, times in own.events.items())
            lines.append(f"{clip} = {{ {inner} }}")
    with open(os.path.join(folder, f"{name}.toml"), "w") as f:
        f.write("\n".join(lines) + "\n")
    print(f"{name}: {triangles} triangles, legs miss at most {getattr(animal, 'worst', 0.0) * scale * 1000:.0f} mm")
    print("[clips]")
    for clip, own in clips.items():
        pace = f", pace = {own.pace * scale:.2f}" if own.pace else ""
        print(f"{clip}  {own.length:.2f} s{pace}")


if __name__ == "__main__":
    main()
