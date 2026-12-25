"""Figures of machines and monsters from the files of an artist, for the tool `tidy` of `agentengine-animation`.

It reads any skeleton, gives the bones other names, and writes a file whose bones are not turned at rest. So a new
movement is a few lines, `figure.bend(frame, "head", about(X, 20))`. It also

- keeps the feet of two legs where they should be: `frame.feet` moves a leg, and not the other way round,
- smooths the normals where the edge is not sharp, and paints darker what lies deep in a corner,
- turns everything so that it looks to -Z.
"""
import math
import os
import random
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "fox", "art"))
from gltf import *  # noqa: E402,F403

X, Y, Z = (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)
NONE = (0.0, 0.0, 0.0)


def flip(v): return (-v[0], v[1], -v[2])
def flip_turn(q): return (-q[0], q[1], -q[2], q[3])
def wave(turns): return math.sin(2 * math.pi * turns)


def keys(points, t):
    """Where a value is between (time, value) with soft ends."""
    if t <= points[0][0]:
        return points[0][1]
    for (a, x), (b, y) in zip(points, points[1:]):
        if t <= b:
            s = smooth(a, b, t)
            return x + (y - x) * s if not isinstance(x, tuple) else mix(x, y, s)
    return points[-1][1]


class Frame:
    """One moment: how each bone is turned in the model compared to rest, how far it is from its place on the bone above,
    how large it is, where the first bone is, and where the feet are: {leg: (place, turn)}, if somebody moved them."""

    def __init__(self, turns, shifts, sizes, at, feet):
        self.turns, self.shifts, self.sizes, self.at, self.feet = turns, shifts, sizes, at, feet

    def copy(self):
        return Frame(dict(self.turns), dict(self.shifts), dict(self.sizes), self.at, dict(self.feet))


class Figure:
    """`bones` are (new name, name in the file, the new name of the one above), the first one first. Several names in the
    file, with spaces between them, become one bone. A bone that the file does not have gets a place instead of a name.
    `legs` are {name: (thigh, shin, foot)}. The nodes in `level` are not turned at rest, whatever the file says."""

    def __init__(self, path, bones, scale, legs=None, level=()):
        self.file, self.scale, self.legs = File(path), scale, legs or {}
        for name in level:
            i = self.index(name)
            above = self.file.places()[self.file.parents[i]]
            self.file.nodes[i]["rotation"] = back(quat_of(above[0]))
        rest = self.file.places()
        self.names = [b[0] for b in bones]
        self.above = {b[0]: b[2] for b in bones}
        self.old = {b[0]: b[1].split()[0] for b in bones if isinstance(b[1], str)}
        self.known = {old: b[0] for b in bones if isinstance(b[1], str) for old in b[1].split()}
        self.node = {new: self.index(old) for new, old in self.old.items()}
        self.at_rest = {new: rest[i] for new, i in self.node.items()}
        self.rest = {b[0]: flip(rest[self.node[b[0]]][1]) if b[0] in self.old else b[1] for b in bones}
        self.rest_turn = {new: flip_turn(quat_of(rows)) for new, (rows, _) in self.at_rest.items()}
        self.places = rest
        self.surfaces = {}
        self.slots, self.soles = {}, {}  # Slots: places for things that it carries, {name: (bone, place, turn)}.
        self.toes = {chain[-1]: next(n for n in self.names if self.above[n] == chain[-1]) for chain in self.legs.values()}
        self.worst = 0.0

    def index(self, name):
        """A joint with this name, and not a mesh with the same one."""
        found = [i for i, n in enumerate(self.file.nodes) if n.get("name") == name]
        joints = {j for s in self.file.json.get("skins", []) for j in s["joints"]}
        if not found:
            raise SystemExit(f"no bone {name}")
        return next((i for i in found if i in joints), next((i for i in found if "mesh" not in self.file.nodes[i]), found[0]))

    def offset(self, name):
        above = self.above[name]
        return sub(self.rest[name], self.rest[above]) if above else self.rest[name]

    def ground(self, leg):
        """Where a foot stands at rest."""
        return self.rest[self.legs[leg][-1]]

    # Surfaces ------------------------------------------------------------------------------------------------------

    def bone_of(self, node):
        """The new bone of a node of the file, or of the nearest one above it that has one."""
        while node is not None:
            name = self.file.nodes[node].get("name")
            if name in self.known and self.index(name) == node:
                return self.known[name]
            node = self.file.parents.get(node)
        return self.names[0]

    def parts(self):
        """Everything that is drawn, cut into pieces that hang together: (material, name of the mesh, triangles). A
        triangle has three corners (point, {bone: weight})."""
        out = []
        for i, node in enumerate(self.file.nodes):
            if "mesh" not in node:
                continue
            skin = self.file.json["skins"][node["skin"]] if "skin" in node else None
            if skin:
                binds = [of_columns(m) for m in self.file.read(skin["inverseBindMatrices"])]
                moves = [join(self.places[j], b) for j, b in zip(skin["joints"], binds)]
                bones = [self.bone_of(j) for j in skin["joints"]]
            for primitive in self.file.json["meshes"][node["mesh"]]["primitives"]:
                read = lambda key: self.file.read(primitive["attributes"][key])
                corners = []
                if skin:
                    for v, joints, weights in zip(read("POSITION"), read("JOINTS_0"), read("WEIGHTS_0")):
                        at, own = NONE, {}
                        whole = sum(weights)
                        for j, w in zip(joints, weights):
                            if w > 0:
                                at = add(at, by(put(moves[j], v), w / whole))
                                own[bones[j]] = own.get(bones[j], 0.0) + w / whole
                        corners.append((flip(at), own))
                else:
                    bone = self.bone_of(i)
                    corners = [(flip(put(self.places[i], v)), {bone: 1.0}) for v in read("POSITION")]
                index = self.file.read(primitive["indices"])
                material = self.file.json["materials"][primitive["material"]]["name"]
                triangles = [tuple(corners[index[k + j]] for j in range(3)) for k in range(0, len(index), 3)]
                out += [(material, node.get("name"), piece) for piece in pieces(triangles)]
        return out

    def add(self, role, triangles, crease=40, soft=1.0, paint=None):
        """Triangles of (point, {bone: weight}) with normals that are smooth up to an edge of `crease` degrees."""
        flat, around = [], {}
        for i, tri in enumerate(triangles):
            a, b, c = (p for p, _ in tri)
            n = cross(sub(b, a), sub(c, a))
            flat.append((unit(n, Y), length(n)))
            for p, _ in tri:
                around.setdefault(near(p), []).append(i)
        limit = math.cos(math.radians(crease))
        for i, tri in enumerate(triangles):
            if flat[i][1] < 1e-9:
                continue
            for p, bones in tri:
                n = NONE
                for k in around[near(p)]:
                    if dot(flat[k][0], flat[i][0]) >= limit:
                        n = add(n, by(flat[k][0], flat[k][1]))
                n = unit(mix(flat[i][0], unit(n, flat[i][0]), soft), flat[i][0])
                self.surfaces.setdefault(role, []).append((p, n, paint or (1.0, 1.0, 1.0), bones))

    def solid(self, role, bone, at, axis, up, rows, parts=12, paint=None):
        """A turned shape such as a dome, a ring or a disc: `rows` are (radius, height, normal outwards, normal up) along
        `axis`. A radius can be two, across and along `up`."""
        axis = unit(axis)
        up = unit(sub(up, by(axis, dot(up, axis))))
        right = cross(up, axis)
        grid = []
        for r, h, out, high in rows:
            wide, tall = r if isinstance(r, tuple) else (r, r)
            row = []
            for k in range(parts):
                a = 2 * math.pi * k / parts
                x, y = math.cos(a), math.sin(a)
                p = add(at, add(add(by(right, x * wide), by(up, y * tall)), by(axis, h)))
                n = unit(add(add(by(right, x * out), by(up, y * out)), by(axis, high)))
                row.append((p, n, paint or (1.0, 1.0, 1.0), {bone: 1.0}))
            grid.append(row)
        for a, b in zip(grid, grid[1:]):
            for k in range(parts):
                j = (k + 1) % parts
                for tri in ((a[k], a[j], b[j]), (a[k], b[j], b[k])):
                    n = cross(sub(tri[1][0], tri[0][0]), sub(tri[2][0], tri[0][0]))
                    if length(n) > 1e-12:
                        self.surfaces.setdefault(role, []).extend(tri)

    def shine(self, role, bone, eye, radii, dots):
        """Lights on an eye that is a ball with these radii: (to its right, up, how large)."""
        for x, y, r in dots:
            deep = math.sqrt(max(0.0, 1 - (x / radii[0]) ** 2 - (y / radii[1]) ** 2))
            out = unit((x / radii[0] ** 2, y / radii[1] ** 2, -deep / radii[2]))
            self.solid(role, bone, add(eye, (x, y, -deep * radii[2])), out, Y, dome(r, 0.45, rows=3), parts=12)

    def shade(self, roles, reach, dark=0.45, low=0.75, grid=0.012):
        """Paints what lies deep in a corner darker, up to `dark`, and what is far below up to `low`. `reach` is how far
        away something can be that takes the light, and `grid` how fine it looks, as a part of the height."""
        points = [c[0] for corners in self.surfaces.values() for c in corners]
        high = max(p[1] for p in points)
        size = high * grid
        full = set()
        for corners in self.surfaces.values():
            for i in range(0, len(corners), 3):
                a, b, c = (corners[i + k][0] for k in range(3))
                n = max(1, int(max(length(sub(b, a)), length(sub(c, a)), length(sub(c, b))) / size * 1.5))
                for u in range(n + 1):
                    for v in range(n + 1 - u):
                        p = add(a, add(by(sub(b, a), u / n), by(sub(c, a), v / n)))
                        full.add(tuple(int(math.floor(x / size)) for x in p))
        ways = []
        for i in range(48):
            y = 1 - 2 * (i + 0.5) / 48
            r, a = math.sqrt(1 - y * y), i * 2.399963
            ways.append((r * math.cos(a), y, r * math.sin(a)))
        known = {}

        def open_(p, n):
            key = (near(p), tuple(round(x, 1) for x in n))
            if key not in known:
                seen = whole = 0.0
                for way in ways:
                    d = dot(way, n)
                    if d < 0.1:
                        continue
                    whole += d
                    far = size * 2.2
                    hit = 0.0
                    while far < reach:
                        q = add(add(p, by(n, size * 1.2)), by(way, far))
                        if q[1] < 0 or tuple(int(math.floor(x / size)) for x in q) in full:
                            hit = 1 - far / reach
                            break
                        far += size * 0.9
                    seen += d * (1 - hit)
                known[key] = seen / whole
            return known[key]

        for role in roles:
            out = []
            for p, n, paint, bones in self.surfaces.get(role, []):
                k = dark + (1 - dark) * smooth(0.25, 0.95, open_(p, n))
                k *= low + (1 - low) * smooth(0.0, 0.75, p[1] / high)
                out.append((p, n, by(paint, k), bones))
            self.surfaces[role] = out

    # Movement ------------------------------------------------------------------------------------------------------

    def still(self):
        return Frame({n: ONE for n in self.names}, {}, {}, self.rest[self.names[0]],
                     {leg: (self.rest[chain[-1]], ONE) for leg, chain in self.legs.items()})

    def frame(self, ways, time):
        """A moment of a clip of the artist."""
        now = self.file.places(ways, time)
        turns, at, sizes = {}, {}, {}
        for name in self.names:
            if name not in self.node:
                turns[name], at[name] = None, None
                continue
            rows, origin = now[self.node[name]]
            turns[name] = normal(mul(flip_turn(quat_of(rows)), back(self.rest_turn[name])))
            at[name] = flip(origin)
        return self.of_places(turns, at, sizes)

    def of_places(self, turns, at, sizes):
        shifts = {}
        for name in self.names:
            above = self.above[name]
            if turns[name] is None:
                turns[name] = turns[above]
                at[name] = add(at[above], turn(turns[above], self.offset(name)))
            elif above:
                d = sub(turn(back(turns[above]), sub(at[name], at[above])), self.offset(name))
                if length(d) > 1e-3:
                    shifts[name] = d
        feet = {leg: (at[chain[-1]], turns[chain[-1]]) for leg, chain in self.legs.items()}
        for chain in self.legs.values():
            for name in chain[1:]:
                shifts.pop(name, None)
        return Frame(turns, shifts, sizes, at[self.names[0]], feet)

    def frames(self, name, begin=0.0, end=None, rate=30):
        """The moments of a clip of the artist, and the seconds between two of them."""
        whole, ways = self.file.clip(name)
        end = min(end or whole, whole)
        count = max(1, round((end - begin) * rate))
        return [self.frame(ways, begin + (end - begin) * i / count) for i in range(count + 1)], (end - begin) / count

    def below(self, bone):
        found = [bone]
        for name in self.names:
            if self.above[name] in found:
                found.append(name)
        return found

    def bend(self, frame, bone, q, feet=False):
        """Turn a bone with all below it, in the axes of the model. Feet stay where they are unless `feet`."""
        below = self.below(bone)
        if feet:
            origin = self.solve(frame)[1][bone]
            for leg, chain in self.legs.items():
                if chain[0] in below:
                    at, turned = frame.feet[leg]
                    frame.feet[leg] = (add(origin, turn(q, sub(at, origin))), normal(mul(q, turned)))
        for name in below:
            frame.turns[name] = normal(mul(q, frame.turns[name]))

    def aim(self, frame, bone, way):
        """Let the bone below this one lie in the direction `way`."""
        first = next(n for n in self.names if self.above[n] == bone)
        self.bend(frame, bone, between(turn(frame.turns[bone], self.offset(first)), way))

    def solve(self, frame):
        """Each bone from the one above it as (turn, place), and where all are in the model."""
        turns = dict(frame.turns)
        at = {self.names[0]: frame.at}
        done = {}
        for name in self.names[1:]:
            above = self.above[name]
            if name in done:
                at[name] = done[name]
                continue
            at[name] = add(at[above], turn(turns[above], add(self.offset(name), frame.shifts.get(name, NONE))))
            for leg, (thigh, shin, foot) in self.legs.items():
                if name != thigh:
                    continue
                goal, turned = frame.feet[leg]
                upper, lower = self.offset(shin), self.offset(foot)
                a, b = length(upper), length(lower)
                way = sub(goal, at[thigh])
                far = length(way)
                if far > (a + b) * 0.9995:
                    self.worst = max(self.worst, far - (a + b))
                    way = by(way, (a + b) * 0.9995 / far)
                    far = length(way)
                # The knee stays in the plane in which the artist has it.
                knee = turn(turns[thigh], upper)
                side = unit(sub(knee, by(way, dot(knee, way) / max(1e-9, far * far))), (0.0, 0.0, -1.0))
                along = (a * a - b * b + far * far) / (2 * far)
                out = math.sqrt(max(0.0, a * a - along * along))
                knee = add(by(unit(way), along), by(side, out))
                turns[thigh] = normal(mul(between(turn(turns[thigh], upper), knee), turns[thigh]))
                turns[shin] = normal(mul(between(turn(turns[shin], lower), sub(way, knee)), turns[shin]))
                turns[foot] = turned
                done[shin], done[foot] = add(at[thigh], knee), add(at[thigh], way)
        out = {}
        for name in self.names:
            above = self.above[name]
            if above is None:
                out[name] = (turns[name], at[name])
            else:
                out[name] = (normal(mul(back(turns[above]), turns[name])), turn(back(turns[above]), sub(at[name], at[above])))
        self.turned = turns
        return out, at

    def lowest(self, frame, bones=None):
        """How high the lowest point is, or the lowest of some bones."""
        at = self.solve(frame)[1]
        turns = self.turned
        if not hasattr(self, "skin"):
            self.skin = list({(near(p), tuple(sorted(b))): (p, b) for c in self.surfaces.values() for p, _, _, b in c}.values())
        low = 1e9
        for p, own in self.skin:
            if bones is None or any(b in bones for b in own):
                low = min(low, sum(w * (at[b][1] + turn(turns[b], sub(p, self.rest[b]))[1]) for b, w in own.items()))
        return low

    def put(self, frame, bone, at, turned):
        """Let a bone, with all below it, be somewhere in the model, turned like this. For what breaks off."""
        above = self.above[bone]
        change = mul(turned, back(frame.turns[bone]))
        for name in self.below(bone):
            frame.turns[name] = normal(mul(change, frame.turns[name]))
        origin = self.solve(frame)[1][above]
        frame.shifts[bone] = sub(turn(back(frame.turns[above]), sub(at, origin)), self.offset(bone))

    def lift(self, frame, up):
        frame.at = add(frame.at, (0.0, up, 0.0))
        for leg, (at, turned) in frame.feet.items():
            frame.feet[leg] = (add(at, (0.0, up, 0.0)), turned)

    def low(self, foot, at, turned):
        """How high the lowest point of a foot is."""
        return min(at[1] + turn(turned, sub(p, self.rest[foot]))[1] for p in self.sole(foot))

    def stand(self, frames, step, speed, travel=None, lift=0.1):
        """Let each foot go back with the ground while it stands, at `speed`, on its toes too. Between two steps it keeps
        the way that the artist has given it, but no lower than `lift` in the middle. `travel` is how far it stands, else
        as long as in the file. Returns when the feet come down, in seconds."""
        count = len(frames) - 1
        whole, downs = count * step, []
        for leg, chain in self.legs.items():
            foot = chain[-1]
            toe = sub(self.rest[self.toes[foot]], self.rest[foot])
            turns = [f.feet[leg][1] for f in frames[:count]]
            path = [add(f.feet[leg][0], turn(q, toe)) for f, q in zip(frames, turns)]
            lows = [self.low(foot, f.feet[leg][0], q) for f, q in zip(frames, turns)]
            stands = [lows[i] < 0.08 and path[(i + 1) % count][2] > path[i][2] for i in range(count)]
            best = (0, 0)
            for i in range(count):
                if stands[i] and not stands[i - 1]:
                    n = next((n for n in range(1, count) if not stands[(i + n) % count]), count)
                    best = max(best, (n, i))
            n, first = best

            def at(t):
                x = (t / step) % count
                return mix(path[int(x)], path[(int(x) + 1) % count], x % 1.0)
            centre, half = (first + n / 2) * step, travel / speed / 2 if travel else n * step / 2
            down, up = centre - half, centre + half
            place = (at(down)[2] + at(up)[2]) / 2
            side = sum(path[(first + k) % count][0] for k in range(n)) / n
            downs.append(down % whole)
            air, d = whole - 2 * half, step / 2
            begin, end = (side, place + speed * half), (side, place - speed * half)
            v_up, v_down = (by(sub(at(t + d), at(t - d)), 1 / (2 * d)) for t in (up, down))
            for i in range(count):
                since = (i * step - down) % whole
                if since <= 2 * half:
                    x, z, high = side, place + speed * (since - half), 0.0
                else:
                    s = (since - 2 * half) / air
                    x, z = (path[i][k] + _bend(a - at(up)[k], (v - v_up[k]) * air, b - at(down)[k], (v - v_down[k]) * air, s)
                            for k, a, b, v in ((0, begin[0], end[0], 0.0), (2, begin[1], end[1], speed)))
                    high = max(lows[i] * smooth(0, 0.25, s) * (1 - smooth(0.75, 1, s)), lift * math.sin(math.pi * s))
                old = sub((x, path[i][1], z), turn(turns[i], toe))
                frames[i].feet[leg] = ((old[0], old[1] + high - self.low(foot, old, turns[i]), old[2]), turns[i])
        frames[-1] = frames[0].copy()
        return downs

    def sole(self, foot):
        if foot not in self.soles:
            self.soles[foot] = [p for c in self.surfaces.values() for p, _, _, b in c if foot in b]
        return self.soles[foot]

    def lay(self, frames, low=0.0):
        """What falls down lies on the ground and not in it."""
        for frame in frames:
            self.lift(frame, max(0.0, low - self.lowest(frame)))


def _bend(a, da, b, db, t):
    """From a to b with these speeds at the ends."""
    t2, t3 = t * t, t * t * t
    return a * (2 * t3 - 3 * t2 + 1) + da * (t3 - 2 * t2 + t) + b * (3 * t2 - 2 * t3) + db * (t3 - t2)


def near(p): return (round(p[0], 4), round(p[1], 4), round(p[2], 4))


def pieces(triangles):
    """Triangles by what hangs together."""
    group = {}

    def first(k):
        while group[k] != k:
            group[k] = group[group[k]]
            k = group[k]
        return k

    for tri in triangles:
        own = [near(p) for p, _ in tri]
        for k in own:
            group.setdefault(k, k)
        for k in own[1:]:
            group[first(k)] = first(own[0])
    out = {}
    for tri in triangles:
        out.setdefault(first(near(tri[0][0])), []).append(tri)
    return list(out.values())


def box(triangles):
    points = [p for tri in triangles for p, _ in tri]
    return tuple(min(c) for c in zip(*points)), tuple(max(c) for c in zip(*points))


def middle(triangles):
    low, high = box(triangles)
    return mix(low, high, 0.5)


def dome(r, deep=1.0, rows=5, tall=1.0, begin=0.0, end=90.0):
    """Rows for `Figure.solid`: the part of a ball from its middle (0) to its top (90 degrees)."""
    out = []
    for i in range(rows + 1):
        a = math.radians(begin + (end - begin) * i / rows)
        out.append(((r * math.cos(a), r * math.cos(a) * tall), r * deep * math.sin(a), math.cos(a) / 1.0, math.sin(a) / deep))
    return out


def ring(inner, outer, low, high, round_=0.2):
    """Rows for `Figure.solid`: a ring with soft edges, open below."""
    e = round_ * min(high - low, outer - inner)
    return [(outer, low, 1, 0), (outer, high - e, 1, 0.3), (outer - e, high, 0.4, 1), (inner + e, high, -0.4, 1),
            (inner, high - e, -1, 0.3), (inner, low, -1, 0)]


def thrown(at, speed, begin, low, t, gravity=9.8, bounce=0.35, stop=3.0):
    """Where something is that flies off at the time `begin` and stays on the ground, with its middle at `low`."""
    t = max(0.0, t - begin)
    (x, y, z), (vx, vy, vz) = at, speed
    slow = (1 - math.exp(-stop * t)) / stop
    height, up, left = y, vy, t
    for _ in range(4):
        land = (up + math.sqrt(max(0.0, up * up + 2 * gravity * (height - low)))) / gravity
        if left <= land:
            return (x + vx * slow, height + up * left - gravity * left * left / 2, z + vz * slow)
        height, up, left = low, bounce * (gravity * land - up), left - land
    return (x + vx * slow, low, z + vz * slow)


def turned_by(frame, q, bone="body"):
    """A turn in the axes of a bone as it is now, not of the model."""
    own = frame.turns[bone]
    return mul(own, mul(q, back(own)))


class Clip:
    def __init__(self, frames, step, loops=False, events=None):
        self.frames, self.step, self.loops, self.events = frames, step, loops, events or {}

    @property
    def length(self):
        return (len(self.frames) - 1) * self.step


def made(length_, still, change, loops=False, rate=30, events=None):
    """A new clip: `change(frame, t)` with the time in seconds moves a copy of `still`."""
    count = max(2, round(length_ * rate))
    frames = []
    for i in range(count + 1):
        frame = still.copy()
        change(frame, length_ * i / count)
        frames.append(frame)
    if loops:
        frames[-1] = frames[0].copy()
    return Clip(frames, length_ / count, loops, events)


def write(figure, name, colors, clips, folder, error=1.0):
    """`colors` are {role: {color, rough, metal, light}}. Writes the .glb and the .toml for `tidy`."""
    scale, out = figure.scale, Writer()
    j = out.json
    number = {n: i for i, n in enumerate(figure.names)}
    j["nodes"] = []
    for bone in figure.names:
        node = {"name": bone, "translation": list(by(figure.offset(bone), scale))}
        children = [number[c] for c in figure.names if figure.above[c] == bone]
        if children:
            node["children"] = children
        j["nodes"].append(node)
    for slot, (bone, at, turned) in figure.slots.items():
        j["nodes"][number[bone]].setdefault("children", []).append(len(j["nodes"]))
        j["nodes"].append({"name": slot, "translation": list(by(sub(at, figure.rest[bone]), scale)), "rotation": list(turned)})
    j["nodes"].append({"name": name, "mesh": 0, "skin": 0})
    j["scenes"], j["scene"] = [{"nodes": [0, len(j["nodes"]) - 1]}], 0
    binds = [(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, *by(figure.rest[n], -scale), 1) for n in figure.names]
    j["skins"] = [{"joints": list(range(len(figure.names))), "skeleton": 0,
                   "inverseBindMatrices": out.numbers(binds, kind="MAT4")}]
    j["materials"], primitives, count = [], [], 0
    linear = lambda text: [((c + 0.055) / 1.055) ** 2.4 if c > 0.04045 else c / 12.92
                           for c in (int(text[i:i + 2], 16) / 255 for i in (1, 3, 5))]
    for role, look in colors.items():
        if role not in figure.surfaces:
            continue
        rows, index, known = [], [], {}
        for p, n, c, bones in figure.surfaces[role]:
            key = (near(p), tuple(round(x, 2) for x in n), tuple(round(x, 2) for x in c), tuple(sorted(bones)))
            if key not in known:
                known[key] = len(rows)
                rows.append((p, n, c, sorted(bones.items(), key=lambda x: -x[1])[:4]))
            index.append(known[key])
        count += len(index) // 3
        weights = [[w for _, w in r[3]] + [0.0] * (4 - len(r[3])) for r in rows]
        weights = [[w / sum(row) for w in row] for row in weights]
        color = linear(look["color"])
        one = {"name": role, "pbrMetallicRoughness": {"baseColorFactor": [*color, 1.0], "metallicFactor": look.get("metal", 0.0),
                                                      "roughnessFactor": look.get("rough", 0.6)}}
        if "light" in look:
            # It shines in its own color, so that another color in `look.colors` shines too.
            one["extras"] = {"glow": look["light"]}
        j["materials"].append(one)
        primitives.append({"material": len(j["materials"]) - 1, "indices": out.numbers(index, "H"), "attributes": {
            "POSITION": out.numbers([by(r[0], scale) for r in rows], bounds=True),
            "NORMAL": out.numbers([r[1] for r in rows]),
            "COLOR_0": out.numbers([tuple(round(min(1.0, max(0.0, c)) * 255) for c in r[2]) + (255,) for r in rows], "B", normalized=True),
            "JOINTS_0": out.numbers([tuple(number[b] for b, _ in r[3]) + (0,) * (4 - len(r[3])) for r in rows], "B"),
            "WEIGHTS_0": out.numbers(weights)}})
    j["meshes"] = [{"name": name, "primitives": primitives}]
    j["animations"] = []
    for clip, own in clips.items():
        times = out.numbers([i * own.step for i in range(len(own.frames))], bounds=True)
        poses = [figure.solve(frame)[0] for frame in own.frames]
        if own.loops:
            poses[-1] = poses[0]
        one = {"name": clip, "samplers": [], "channels": []}
        for bone in figure.names:
            turns = [pose[bone][0] for pose in poses]
            for i in range(1, len(turns)):
                if sum(a * b for a, b in zip(turns[i], turns[i - 1])) < 0:
                    turns[i] = tuple(-x for x in turns[i])
            ways = [("rotation", turns), ("translation", [by(pose[bone][1], scale) for pose in poses])]
            sizes = [f.sizes.get(bone, 1.0) for f in own.frames]
            sizes = [s if isinstance(s, tuple) else (s, s, s) for s in sizes]
            if any(abs(x - 1) > 1e-3 for s in sizes for x in s):
                if own.loops:
                    sizes[-1] = sizes[0]
                ways.append(("scale", sizes))
            for way, values in ways:
                one["samplers"].append({"input": times, "output": out.numbers(values), "interpolation": "LINEAR"})
                one["channels"].append({"sampler": len(one["samplers"]) - 1, "target": {"node": number[bone], "path": way}})
        j["animations"].append(one)
    glb = os.path.join(folder, f"{name}.glb")
    out.save(glb)
    lines = [f'files = ["{glb}"]', f'out = "{os.path.join(folder, "out", name + ".glb")}"', "turn = 0", "ground = false",
             f"error = {error}", "[events]"]
    for clip, own in clips.items():
        if own.events:
            inner = ", ".join(f"{event} = [{', '.join(f'{t:.3f}' for t in sorted(times))}]" for event, times in own.events.items())
            lines.append(f"{clip} = {{ {inner} }}")
    with open(os.path.join(folder, f"{name}.toml"), "w") as f:
        f.write("\n".join(lines) + "\n")
    print(f"{name}: {count} triangles, {len(figure.names)} bones, legs miss at most {figure.worst * scale * 1000:.0f} mm")
    print("[clips]")
    for clip, own in clips.items():
        print(f"{clip}  {own.length:.2f} s")
