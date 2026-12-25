"""The clips of the animals: those of the artist with feet that stand, and new ones."""
import math

from gltf import *  # noqa: F403

X, Y, Z = (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)
WALK = {"hind.l": 0.0, "fore.l": 0.25, "hind.r": 0.5, "fore.r": 0.75}
TROT = {"hind.l": 0.0, "fore.r": 0.02, "hind.r": 0.5, "fore.l": 0.52}


def hermite(a, da, b, db, t):
    """From a to b with these speeds at the ends."""
    t2, t3 = t * t, t * t * t
    return a * (2 * t3 - 3 * t2 + 1) + da * (t3 - 2 * t2 + t) + b * (3 * t2 - 2 * t3) + db * (t3 - t2)


def stand(animal, frames, step, speed, travel=None, lift=0.0, backwards=False):
    """Let each foot go back with the ground while it stands, at `speed`. Between two steps it keeps the way that the
    artist has given it, moved so that it fits. Returns when the feet come down, in seconds."""
    count = len(frames) - 1
    whole = count * step
    sign = -1 if backwards else 1
    downs = []
    for leg in animal.legs:
        ground = animal.ground(leg)[1]
        path = [frames[i % count].feet[leg][0] for i in range(count + 1)]
        speeds = [(path[(i + 1) % count][2] - path[i][2]) / step * sign for i in range(count)]
        low = [path[i][1] < ground + 0.05 and speeds[i] > 0 for i in range(count)]
        # The longest time on the ground, around the end of the clip too.
        best = (0, 0)
        for i in range(count):
            if low[i] and not low[i - 1]:
                n = 0
                while n < count and low[(i + n) % count]:
                    n += 1
                best = max(best, (n, i))
        n, first = best
        if not n:
            raise SystemExit(f"{leg} never stands")
        at = lambda t: _at(path, count, step, t)
        middle, half = (first + n / 2) * step, n * step / 2
        if travel:
            half = travel / speed / 2
        centre = (at(middle - half)[2] + at(middle + half)[2]) / 2
        side = sum(path[(first + k) % count][0] for k in range(n)) / n
        down, up = middle - half, middle + half
        downs.append(down % whole)
        air = whole - 2 * half
        begin, end = (side, ground, centre + sign * speed * half), (side, ground, centre - sign * speed * half)
        d = step / 2
        v_begin, v_end = (by(sub(at(t + d), at(t - d)), 1 / (2 * d)) for t in (up, down))
        for i in range(count):
            t = i * step
            since = (t - down) % whole
            if since <= 2 * half:
                p = (side, ground, centre + sign * speed * (since - half))
            else:
                s = (since - 2 * half) / air
                source = at(t)
                move = (0.0, 0.0, sign * speed)
                offset = tuple(hermite(begin[k] - at(up)[k], (move[k] - v_begin[k]) * air, end[k] - at(down)[k],
                                       (move[k] - v_end[k]) * air, s) for k in range(3))
                p = add(source, offset)
                p = (p[0], max(p[1], ground + lift * math.sin(math.pi * s) ** 2), p[2])
            frames[i].feet[leg] = (p, frames[i].feet[leg][1])
    frames[-1] = frames[0].copy()
    return downs


def _at(path, count, step, t):
    x = (t / step) % count
    i = int(x)
    return mix(path[i % count], path[(i + 1) % count], x - i)


def trot(animal, base, length, speed, duty=0.46, lift=0.42, bob=0.07, reach=0.0):
    """Two legs that are across from each other move together."""
    count = round(length * 60)
    step = length / count
    frames, downs = [], []
    for i in range(count + 1):
        t = i / count
        frame = base.copy()
        wave = lambda turns, late=0.0: math.sin(2 * math.pi * (turns * t - late))
        # The body falls onto each pair of legs, and flies a little after it.
        frame.hips = add(frame.hips, (0.0, -bob * math.cos(4 * math.pi * (t - duty / 2)) - bob * 0.5, 0.0))
        animal.bend(frame, "hips", about(X, 1.2 * wave(2, 0.10)))
        animal.bend(frame, "hips", about(Y, 2.5 * wave(1, 0.0)))
        animal.bend(frame, "spine2", about(Y, -5.0 * wave(1, 0.0)))
        animal.bend(frame, "neck", about(Y, 2.5 * wave(1, 0.0)))
        animal.bend(frame, "neck", about(X, -2.5 * wave(2, 0.22)))
        animal.bend(frame, "head", about(X, 1.8 * wave(2, 0.25)))
        for k, name in enumerate(n for n in animal.names if n.startswith("tail")):
            animal.bend(frame, name, mul(about(Y, 3.0 * wave(1, 0.1 + 0.06 * k)), about(X, 2.5 * wave(2, 0.1 + 0.07 * k))))
        for leg, phase in TROT.items():
            fore = leg.startswith("fore")
            rest = animal.ground(leg)
            stands, air = duty * length, (1 - duty) * length
            half = speed * stands / 2
            p = (t - phase) % 1.0
            if i == 0:
                downs.append(phase * length)
            if p <= duty:
                z = -half + speed * p * length
                y = 0.0
                pitch = -28 * smooth(0.55, 1.0, p / duty)
            else:
                s = (p - duty) / (1 - duty)
                z = hermite(half, speed * air, -half, speed * air, s)
                y = lift * (1.0 if fore else 0.8) * math.sin(math.pi * s ** 0.85)
                hang = -75 if fore else -50
                pitch = -28 * (1 - smooth(0.0, 0.3, s)) + hang * math.sin(math.pi * min(1.0, s * 1.15)) ** 1.0 * (1 - smooth(0.55, 1, s))
            frame.feet[leg] = ((rest[0] * 0.85, rest[1] + y, rest[2] + z - reach), about(X, pitch))
        frames.append(frame)
    frames[-1] = frames[0].copy()
    return frames, step, downs


def turning(animal, base, way, length=0.8, rate=90.0, duty=0.68, lift=0.2):
    """Steps on the spot while the body turns, to the right for `way` = 1."""
    count = round(length * 60)
    frames, downs = [], []
    for i in range(count + 1):
        t = i / count
        frame = base.copy()
        wave = lambda turns, late=0.0: math.sin(2 * math.pi * (turns * t - late))
        frame.hips = add(frame.hips, (0.02 * wave(1), -0.03 + 0.02 * wave(2), 0.0))
        look(animal, frame, -way * 16)
        half = rate * duty * length / 2
        for leg, phase in WALK.items():
            rest = animal.ground(leg)
            p = (t - phase) % 1.0
            if i == 0:
                downs.append(phase * length)
            if p <= duty:
                angle, y = -half + rate * p * length, 0.0
                pitch = 0.0
            else:
                s = (p - duty) / (1 - duty)
                air = (1 - duty) * length
                angle = hermite(half, rate * air, -half, rate * air, s)
                y = lift * math.sin(math.pi * s)
                pitch = -45 * math.sin(math.pi * s) * (1 - s)
            q = about(Y, way * angle)
            frame.feet[leg] = (add(turn(q, rest), (0.0, y, 0.0)), mul(q, about(X, pitch)))
        frames.append(frame)
    frames[-1] = frames[0].copy()
    return frames, length / count, downs


def shorter(frames, count):
    """Leaves out a part in the middle, between two moments that look alike, so that about `count` frames are left."""
    def apart(a, b):
        return sum((x - y) ** 2 for name in a.turns for x, y in zip(a.turns[name], b.turns[name]))

    last = len(frames) - 1
    pairs = ((apart(frames[i], frames[i + last - n]), i, i + last - n)
             for n in range(count - 8, count + 9) for i in range(last // 4, n - last // 8))
    _, a, b = min(pairs)
    out = frames[:a] + frames[b:]
    # The rest of the difference goes into the frames around the cut.
    for k in range(1, 9):
        part = 0.5 * (1 - k / 9)
        for at, other in ((a - k, frames[b - k]), (a + k - 1, frames[a + k - 1])):
            frame = out[at].copy()
            frame.turns = {n: slerp(q, other.turns[n], part) for n, q in frame.turns.items()}
            out[at] = frame
    return out


def look(animal, frame, degrees, tail=0.8):
    """Neck and head to the left by so many degrees, and the tail to the other side."""
    necks = [n for n in animal.names if n.startswith("neck") or n == "head"]
    for name in necks:
        animal.bend(frame, name, about(Y, degrees / len(necks)))
    tails = [n for n in animal.names if n.startswith("tail")]
    for name in tails:
        animal.bend(frame, name, about(Y, tail * degrees / len(tails)))


def nod(animal, frame, degrees, bones=("neck", "head")):
    """Neck and head up by so many degrees."""
    necks = [n for n in animal.names if n.startswith(bones)]
    for name in necks:
        animal.bend(frame, name, about(X, degrees / len(necks)))


def level(animal, frames, high):
    """In the air the game lifts the body, so the clip must not: the hips stay at one height. They are only higher where
    the legs are so long that they would be in the ground when it lands."""
    for frame in frames:
        lowest = min(at[1] - animal.ground(leg)[1] for leg, (at, _) in frame.feet.items())
        up = max(high - frame.hips[1], -lowest)
        frame.hips = add(frame.hips, (0.0, up, 0.0))
        for leg, (at, turned) in frame.feet.items():
            frame.feet[leg] = (add(at, (0.0, up, 0.0)), turned)


def above_ground(animal, frames, bones=("head",)):
    """The larger head does not dig into the ground: the neck stays a little higher."""
    lifts = []
    for frame in frames:
        lift = 0.0
        while lift < 60:
            try_ = frame.copy()
            nod(animal, try_, lift)
            if animal.lowest(try_, bones) > 0.03:
                break
            lift += 2
        lifts.append(lift)
    # No jerk where it begins to help.
    count = len(lifts)
    for _ in range(3):
        lifts = [max(lifts[i], (lifts[max(0, i - 1)] + lifts[min(count - 1, i + 1)]) / 2) for i in range(count)]
    for frame, lift in zip(frames, lifts):
        nod(animal, frame, lift)


def lay(animal, frames, low=0.0):
    """What falls down lies on the ground and not in it."""
    for frame in frames:
        up = low - animal.lowest(frame)
        if up > 0:
            frame.hips = add(frame.hips, (0.0, up, 0.0))
            for leg, (at, turned) in frame.feet.items():
                frame.feet[leg] = (add(at, (0.0, up, 0.0)), turned)


def between_keys(keys, t):
    """Where a value is between (time, value) with soft ends."""
    for (a, x), (b, y) in zip(keys, keys[1:]):
        if t <= b:
            return x + (y - x) * smooth(a, b, t)
    return keys[-1][1]


def call(animal, base, up, seconds=2.6, shake=0.0, crouch=0.0, ears=-25.0):
    """The head goes up and calls: a wolf howls, a stag roars, a horse shakes its head."""
    count = round(seconds * 30)
    frames = []
    hold = (0.24 * seconds, 0.74 * seconds)
    for i in range(count + 1):
        t = i * seconds / count
        frame = base.copy()
        part = between_keys([(0.0, 0.0), (0.09 * seconds, -0.16), (hold[0], 1.0), (hold[1], 1.0), (seconds, 0.0)], t)
        breath = math.sin(2 * math.pi * 5.0 * t) * smooth(hold[0], hold[0] + 0.3, t) * (1 - smooth(hold[1] - 0.2, hold[1], t))
        nod(animal, frame, up * part + 1.2 * breath)
        look(animal, frame, shake * breath * 3, tail=0.0)
        animal.bend(frame, "spine2", about(X, 5 * part))
        frame.hips = add(frame.hips, (0.0, -crouch * max(0.0, part), 0.0))
        for side in "lr":
            if f"ear.{side}" in animal.names:
                animal.bend(frame, f"ear.{side}", about(X, -ears * max(0.0, part)))
        frames.append(frame)
    return frames, seconds / count


def sit(animal, base, seconds=0.7, tilt=38, ahead=0.30, tail=0.0):
    """Down on the haunches, as a dog does it. The shoulders stay where they are."""
    count = round(seconds * 30)
    tails = [n for n in animal.names if n.startswith("tail")]

    def pose(part):
        frame = base.copy()
        before = animal.solve(frame)[1]["upper_arm.l"]
        animal.bend(frame, "hips", about(X, tilt * part))
        nod(animal, frame, -tilt * 0.75 * part)
        after = animal.solve(frame)[1]["upper_arm.l"]
        frame.hips = add(frame.hips, (0.0, before[1] - after[1], before[2] - after[2]))
        for leg, (at, turned) in base.feet.items():
            if leg.startswith("hind"):
                step = math.sin(math.pi * part) * 0.12
                side = 0.12 if at[0] > 0 else -0.12
                goal = frame.hips[2] - ahead
                frame.feet[leg] = ((at[0] + side * part, at[1] + step, at[2] + (goal - at[2]) * part), turned)
        # The tail lies on the ground.
        animal.bend(frame, tails[0], about(X, -tilt * 0.35 * part))
        for name in tails[1:]:
            for _ in range(30):
                if animal.lowest(frame, (name,)) > 0.01 - 0.3 * (1 - part):
                    break
                animal.bend(frame, name, about(X, -4))
        return frame

    return [pose(smooth(0.0, 1.0, i / count)) for i in range(count + 1)], seconds / count


def breathe(animal, still, seconds=3.2):
    """A pose that is held, with a little life in it."""
    count = round(seconds * 15)
    frames = []
    for i in range(count + 1):
        t = 2 * math.pi * i / count
        frame = still.copy()
        nod(animal, frame, 1.6 * math.sin(t))
        look(animal, frame, 3.0 * math.sin(t + 1.0), tail=0.0)
        tails = [n for n in animal.names if n.startswith("tail")]
        for k, name in enumerate(tails):
            animal.bend(frame, name, about(Y, 2.2 * math.sin(2 * t - 0.5 * k)))
        for side in "lr":
            if f"ear.{side}" in animal.names:
                flick = math.exp(-((i / count - (0.35 if side == "l" else 0.7)) * 28) ** 2)
                animal.bend(frame, f"ear.{side}", about(X, 14 * flick))
        frames.append(frame)
    frames[-1] = frames[0].copy()
    return frames, seconds / count


def flight(animal, still, seconds=0.5):
    """A long fall: the legs reach for the ground, and nothing is quite still."""
    count = round(seconds * 30)
    frames = []
    for i in range(count + 1):
        t = 2 * math.pi * i / count
        frame = still.copy()
        for k, (leg, (at, turned)) in enumerate(still.feet.items()):
            frame.feet[leg] = (add(at, (0.0, 0.04 * math.sin(t + k * 1.6), 0.05 * math.cos(t + k * 1.6))), turned)
        for k, name in enumerate(n for n in animal.names if n.startswith("tail")):
            animal.bend(frame, name, about(X, 3.0 * math.sin(t - 0.6 * k)))
        frames.append(frame)
    frames[-1] = frames[0].copy()
    return frames, seconds / count


def clips_of(animal):
    from creature import Clip
    want = animal.want
    out = {}
    names = {a["name"] for a in animal.file.json["animations"]}

    def take(new, old, begin=0.0, end=None, loops=False, rate=30, events=None):
        frames, step = animal.frames(old, begin, end, rate)
        out[new] = Clip(frames, step, loops, events)
        return out[new]

    idle = take("idle", "Idle", loops=True)
    base = idle.frames[0]
    take("look", want.get("look", "Idle_2"))
    eat = take("eat", "Eating", loops=True)
    if "eats" in want:
        eat.frames = shorter(eat.frames, round(want["eats"] / eat.step))
    above_ground(animal, eat.frames)

    walk = take("walk", "Walk", loops=True, rate=60)
    walk.events = {"footstep": stand(animal, walk.frames, walk.step, want["walk"], lift=0.12)}
    walk.pace = want["walk"]

    frames = [f.copy() for f in reversed(walk.frames)]
    downs = stand(animal, frames, walk.step, want["walk"], backwards=True)
    out["walk_back"] = Clip(frames, walk.step, True, {"footstep": downs}, want["walk"])

    own = dict(want["trot"])
    frames, step, downs = trot(animal, base, **own)
    out["trot"] = Clip(frames, step, True, {"footstep": downs}, own["speed"])

    gallop = take("gallop", "Gallop", loops=True, rate=60)
    own = want["gallop"]
    gallop.events = {"footstep": stand(animal, gallop.frames, gallop.step, own["speed"], own["travel"], lift=0.35)}
    gallop.pace = own["speed"]

    for name, way in (("turn_left", -1), ("turn_right", 1)):
        frames, step, downs = turning(animal, base, way, **want.get("turning", {}))
        out[name] = Clip(frames, step, True, {"footstep": downs})
    for name, way in (("bend_left", 1), ("bend_right", -1), ("bend_none", 0)):
        bent = base.copy()
        look(animal, bent, want.get("bend", 34) * way)
        out[name] = Clip([base.copy(), bent], 0.1, False)

    if "Attack" in names:
        take("strike", "Attack")
    else:
        take("strike", "Attack_Headbutt")
        take("kick", "Attack_Kick")
    above_ground(animal, out["strike"].frames)
    take("hurt", "Idle_HitReact1")
    take("hurt_hard", "Idle_HitReact2")
    lay(animal, take("die", "Death").frames)

    begin, top, down = want["jump"]
    level(animal, take("jump", "Gallop_Jump", begin, top).frames, base.hips[1])
    still = animal.frames("Gallop_Jump", top, down)[0][-1]
    level(animal, [still], base.hips[1])
    out["fall"] = Clip(*flight(animal, still), True)
    take("land", "Jump_ToIdle" if "Jump_ToIdle" in names else "Jump_toIdle", want["land"])

    if "call" in want:
        out[want["call"].get("name", "call")] = Clip(*call(animal, base, **{k: v for k, v in want["call"].items() if k != "name"}), False)
    if "sit" in want:
        frames, step = sit(animal, base, **want["sit"])
        out["sit"] = Clip(frames, step, False)
        out["sitting"] = Clip(*breathe(animal, frames[-1]), True)
    return out
