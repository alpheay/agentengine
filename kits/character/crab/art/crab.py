"""Makes the crab out of "Crab" (CC0) for the tool `tidy`.

    python3 crab.py Crab.gltf OUT_FOLDER

New are claws that open, six legs that walk, larger claws, light in the eyes, darker corners, a skeleton of its own, and
all clips.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "robot", "art"))
from figure import *  # noqa: E402,F403

SCALE = 0.52
COLORS = {
    "shell": dict(color="#f0522b", rough=0.45),
    "dark": dict(color="#8e2420", rough=0.45),
    "black": dict(color="#201318", rough=0.18),
    "white": dict(color="#ffffff", rough=0.4),
    "tongue": dict(color="#d8486a", rough=0.6),
}
MIDDLE = (0.0, 0.66, 0.0)
SIDES = (("l", -1), ("r", 1))
SHOULDER, WRIST, HINGE = (0.58, 0.64, -0.15), (0.76, 0.76, -0.14), (0.87, 0.90, -0.14)
SLIT = unit((0.40, 0.17, 0.0))
LARGE = 1.45  # So much larger the claws are.
HIPS = [(0.56, 0.30, -0.32), (0.60, 0.30, -0.02), (0.56, 0.30, 0.32)]
STANDS = [(0.90, 0.0, -0.56), (1.02, 0.0, -0.02), (0.90, 0.0, 0.50)]  # Where the tip of each leg stands.
FLOATS = 0.13  # So high its belly is above the ground.


def claw(p):
    """The claw is larger than that of the artist, and the arm is not."""
    k = 1 + (LARGE - 1) * smooth(0.68, 0.86, p[0])
    return add(WRIST, by(sub(p, WRIST), k)) if k > 1 else p


BONES = [("body", "Head Body Head2 Head3", None), ("shell", MIDDLE, "body"), ("mouth", "Mouth", "shell"),
         ("teeth", (0.0, 0.60, -0.57), "shell"), ("eyes", (0.0, 0.73, -0.42), "shell")]
for S, X_ in SIDES:
    BONES += [(f"brow.{S}", f"Eyebrow.{S.upper()}", "shell"), (f"arm.{S}", (X_ * SHOULDER[0], *SHOULDER[1:]), "shell"),
              (f"claw.{S}", (X_ * WRIST[0], *WRIST[1:]), f"arm.{S}"),
              (f"pincer.{S}", (lambda h: (X_ * h[0], *h[1:]))(claw(HINGE)), f"claw.{S}")]
    for I in range(3):
        BONES.append((f"leg_{I + 1}.{S}", (X_ * HIPS[I][0], *HIPS[I][1:]), "body"))
        # Two feet are enough for the engine to see how fast it walks.
        BONES.append((f"foot.{S}" if I == 1 else f"tip_{I + 1}.{S}", (X_ * 0.80, 0.02, HIPS[I][2]), f"leg_{I + 1}.{S}"))


def mirror(p, x): return (x * p[0], p[1], p[2])


def shape(crab):
    crab.tips = {}
    for material, _, piece in crab.parts():
        low, high = box(piece)
        x = 1 if low[0] > 0 else -1
        s = "r" if x > 0 else "l"
        role = {"Main": "shell", "Main_Dark": "dark", "Black": "black", "White": "white"}[material]
        bone, count = "shell", len(piece)
        if role == "shell" and count == 252:
            arm(crab, piece, x, s)
            continue
        if role == "shell" and count == 104:
            leg(crab, piece, x, s)
            continue
        if role == "white":
            bone = "teeth"
        elif role == "black" and count == 168:
            bone = "eyes"
        elif role == "shell" and count == 64:
            role, bone = "tongue", "mouth"
        elif role == "dark" and high[1] < 1.25:
            bone = f"brow.{s}"
        if bone != "shell":
            piece = [tuple((p, {bone: 1.0}) for p, _ in tri) for tri in piece]
        else:
            piece = [tuple((p, {("mouth" if b == "mouth" else "shell"): sum(w for c, w in own.items() if (c == "mouth") == (b == "mouth"))
                                for b in own}) for p, own in tri) for tri in piece]
        crab.add(role, piece, crease=60)
    for _, x in SIDES:
        crab.shine("white", "eyes", (0.44 * x, 0.725, -0.415), (0.20, 0.295, 0.20), [(-0.045, 0.14, 0.066), (0.025, -0.10, 0.030)])
    # At rest it stands on the ground, like everything that `agentengine motion` measures.
    up = (0.0, -min(c[0][1] for corners in crab.surfaces.values() for c in corners), 0.0)
    crab.surfaces = {role: [(add(c[0], up), *c[1:]) for c in corners] for role, corners in crab.surfaces.items()}
    crab.rest = {bone: add(at, up) for bone, at in crab.rest.items()}
    crab.shade(("shell", "dark", "black"), reach=0.24, dark=0.50, low=0.72)


def arm(crab, piece, x, s):
    """Cuts the claw along its slit, so that the upper half opens."""
    along = lambda p: dot(sub(mirror(p, x), HINGE), SLIT)
    beyond = [tri for tri in piece if min(along(p) for p, _ in tri) > 0.02]
    halves = sorted(pieces(beyond), key=lambda half: -sum(p[1] - 0.5 * abs(p[0]) for t in half for p, _ in t) / len(half))
    upper = {near(p) for tri in halves[0] for p, _ in tri}

    def bones(p):
        q = mirror(p, x)
        above = near(p) in upper or (along(p) <= 0.06 and dot(sub(q, HINGE), (-SLIT[1], SLIT[0], 0.0)) > 0.005 and q[0] > 0.8)
        k = smooth(-0.06, 0.05, along(p)) if above else 0.0
        hand = smooth(0.66, 0.76, q[0]) * (1 - k)
        return {b: w for b, w in ((f"arm.{s}", 1 - k - hand), (f"claw.{s}", hand), (f"pincer.{s}", k)) if w > 1e-4}
    for tri in piece:
        tri = tuple((mirror(claw(mirror(p, x)), x), bones(p), p) for p, _ in tri)
        ends = min(along(p) for _, _, p in tri) > 0.17
        crab.tips.setdefault("dark" if ends else "shell", []).append(tuple((p, b) for p, b, _ in tri))
    if len(crab.tips["shell"]) + len(crab.tips["dark"]) == 504:
        for role, triangles in crab.tips.items():
            crab.add(role, triangles, crease=50)


def leg(crab, piece, x, s):
    i = min(range(3), key=lambda i: abs(HIPS[i][2] - middle(piece)[2]))
    hip = crab.rest[f"leg_{i + 1}.{s}"]
    grown = [tuple(add(hip, tuple(k * d for k, d in zip((1.35, 1.25, 1.1), sub(p, hip)))) for p, _ in tri) for tri in piece]
    low = min(p[1] for tri in grown for p in tri)
    ends = [p for tri in grown for p in tri if p[1] < low + 0.03]
    tip = by(tuple(map(sum, zip(*ends))), 1 / len(ends))
    foot = f"foot.{s}" if i == 1 else f"tip_{i + 1}.{s}"
    crab.rest[foot] = (tip[0], low, tip[2])

    def bones(p):
        k = 1 - smooth(0.04, 0.16, p[1] - low)
        return {b: w for b, w in ((f"leg_{i + 1}.{s}", 1 - k), (foot, k)) if w > 1e-4}
    crab.add("shell", [tuple((p, bones(p)) for p in tri) for tri in grown], crease=60)


def step_to(crab, frame, i, s, goal):
    """The tip of a leg is at a place in the model, whatever the body does."""
    bone = f"leg_{i + 1}.{s}"
    foot = f"foot.{s}" if i == 1 else f"tip_{i + 1}.{s}"
    body = frame.turns["body"]
    hip = add(frame.at, turn(body, crab.offset(bone)))
    way, own = sub(goal, hip), crab.offset(foot)
    q = between(own, way)
    for name in (bone, foot):
        frame.turns[name] = q
    rest = sub(way, turn(q, own))
    frame.shifts[bone] = turn(back(body), rest)
    # The end of the leg stays upright, so it does not dig into the ground.
    frame.turns[foot] = slerp(ONE, q, 0.35)


def place(i, s, dx=0.0, dy=0.0, dz=0.0, wide=1.0):
    x = -1 if s == "l" else 1
    at = STANDS[i]
    return (x * at[0] * wide + dx, at[1] + dy, at[2] * wide + dz)


def stand(crab, frame, wide=1.0, up=0.0):
    for s, _ in SIDES:
        for i in range(3):
            step_to(crab, frame, i, s, place(i, s, wide=wide, dy=up))


def arms(crab, frame, front=0.0, up=0.0, turned=0.0, open_=0.0, only=None):
    """Both arms alike: to the front, up, turned around themselves, and how far the claws are open. Degrees."""
    for s, x in SIDES:
        if only and s != only:
            continue
        crab.bend(frame, f"pincer.{s}", about(Z, x * open_))
        crab.bend(frame, f"claw.{s}", about(X, turned))
        crab.bend(frame, f"arm.{s}", mul(about(Y, x * front), about(Z, x * up)))


def brows(frame, crab, angry):
    """-1 is afraid, 1 is angry."""
    for s, x in SIDES:
        crab.bend(frame, f"brow.{s}", about(Z, x * 16 * angry))
        frame.shifts[f"brow.{s}"] = (0.0, 0.05 * max(0.0, -angry) - 0.035 * max(0.0, angry), 0.0)


def lid(frame, open_, wide=1.0):
    frame.sizes["eyes"] = (wide, max(0.05, open_), wide)


def mouth(frame, open_):
    shut = 1 - open_
    frame.shifts["mouth"] = (0.0, 0.200 * shut, 0.010 * shut)
    frame.shifts["teeth"] = (0.0, 0.10 * max(0.0, shut), 0.10 * smooth(0.5, 1.0, shut))


def swell(frame, tall, wide=None):
    """The shell is taller and thinner, or lower and wider. Its belly stays where it is."""
    wide = wide or 1 / math.sqrt(tall)
    frame.sizes["shell"] = (wide, tall, wide)
    frame.shifts["shell"] = (0.0, 0.66 * (tall - 1), 0.0)


def blink(t, *times):
    return 1 - max(math.exp(-((t - at) / 0.045) ** 2) for at in times)


def clips(crab):
    out = {}
    still = crab.still()
    still.at = add(MIDDLE, (0.0, FLOATS, 0.0))
    mouth(still, 0.0)
    arms(crab, still, 24, 6, 0, 12)

    def rest(frame, t=0.0):
        stand(crab, frame)

    def idle(frame, t):
        k = t / 3.0
        frame.at = add(frame.at, (0.0, 0.016 * wave(2 * k), 0.0))
        swell(frame, 1 + 0.022 * wave(2 * k + 0.1))
        snap = lambda at: math.exp(-((t - at) / 0.05) ** 2)
        for s, x in SIDES:
            shut = snap(1.42) + snap(1.62) if s == "r" else snap(2.3)
            crab.bend(frame, f"pincer.{s}", about(Z, x * (10 * wave(k + 0.2) - 24 * shut)))
            crab.bend(frame, f"arm.{s}", mul(about(Z, x * (5 * wave(2 * k - 0.1) + 5 * shut)), about(Y, x * 4 * wave(k + (0.5 if x > 0 else 0)))))
        lid(frame, blink(t, 0.8, 2.6, 2.75))
        rest(frame)
    out["idle"] = made(3.0, still, idle, True)

    def walking(whole, way, travel, lean=0.0):
        """Three legs stand while the other three step. `way` is where it goes."""
        def change(frame, t):
            k = t / whole
            frame.at = add(frame.at, (0.0, 0.035 * wave(2 * k + 0.12), 0.0))
            crab.bend(frame, "body", mul(about(Z, 3.5 * wave(k) - lean * way[0]), about(X, lean * way[2] + 1.5 * wave(2 * k))))
            for s, x in SIDES:
                crab.bend(frame, f"arm.{s}", mul(about(Z, x * 7 * wave(2 * k - 0.15)), about(Y, x * 5 * wave(k))))
                crab.bend(frame, f"pincer.{s}", about(Z, x * 7 * wave(2 * k)))
                for i in range(3):
                    p = (k + (0.0 if (i + (s == "r")) % 2 else 0.5)) % 1.0
                    if p < 0.5:
                        along, high = travel * (0.5 - 2 * p), 0.0
                    else:
                        u = 2 * p - 1
                        along, high = -travel / 2 * _end(u, travel), 0.17 * math.sin(math.pi * u)
                    step_to(crab, frame, i, s, place(i, s, along * way[0], high, along * way[2]))
        return change

    def _end(u, travel):
        """From 1 to -1, and it goes on at the speed of the ground at both ends."""
        a, slope = 2 * u - 1, 2.0
        return -(a * (1 + slope / 2) - a ** 3 * slope / 2) if slope else -a
    out["walk"] = made(0.32, still, walking(0.32, (0, 0, -1), 0.40, 3), True, rate=50, events={"footstep": [0.0, 0.16]})
    out["walk_back"] = made(0.32, still, walking(0.32, (0, 0, 1), 0.36, 3), True, rate=50, events={"footstep": [0.0, 0.16]})
    out["walk_left"] = made(0.28, still, walking(0.28, (-1, 0, 0), 0.40, 5), True, rate=50, events={"footstep": [0.0, 0.14]})
    out["walk_right"] = made(0.28, still, walking(0.28, (1, 0, 0), 0.40, 5), True, rate=50, events={"footstep": [0.0, 0.14]})

    def turning(way):
        def change(frame, t):
            k = t / 0.36
            for s, x in SIDES:
                crab.bend(frame, f"arm.{s}", about(Z, x * 5 * wave(2 * k)))
                for i in range(3):
                    p = (k + (0.0 if (i + (s == "r")) % 2 else 0.5)) % 1.0
                    u = 2 * p - 1
                    angle, high = (0.5 - 2 * p, 0.0) if p < 0.5 else (-_end(u, 1) / 2, 0.15 * math.sin(math.pi * u))
                    # The ground goes the other way round.
                    at = turn(about(Y, -way * 26 * angle), place(i, s))
                    step_to(crab, frame, i, s, (at[0], high, at[2]))
        return change
    out["turn_left"] = made(0.36, still, turning(-1), True, rate=50)
    out["turn_right"] = made(0.36, still, turning(1), True, rate=50)

    # Blows ---------------------------------------------------------------------------------------------------------
    def snap(side):
        x = 1 if side == "r" else -1
        other = "l" if side == "r" else "r"

        def change(frame, t):
            back_ = keys([(0, 0), (0.16, 1), (0.26, 0)], t)
            go = keys([(0.14, 0), (0.25, 1), (0.36, 0.95), (0.62, 0)], t)
            frame.at = add(frame.at, (0.0, -0.05 * back_ - 0.02 * go, 0.12 * back_ - 0.26 * go))
            crab.bend(frame, f"pincer.{side}", about(Z, x * keys([(0, 0), (0.15, 42), (0.25, 42), (0.29, -14), (0.42, -14), (0.6, 0)], t)))
            crab.bend(frame, f"claw.{side}", about(Y, x * 14 * go))
            crab.bend(frame, f"arm.{side}", mul(about(Y, x * (48 * go - 22 * back_)), about(Z, x * (16 * back_ - 8 * go))))
            frame.sizes[f"arm.{side}"] = (1 + 0.45 * go, 1, 1)
            crab.bend(frame, f"arm.{other}", about(Y, (-x) * -16 * go))
            crab.bend(frame, "body", mul(about(Y, x * (26 * go - 14 * back_)), about(X, 5 * back_ - 7 * go)))
            brows(frame, crab, max(back_, go))
            mouth(frame, 0.5 * go)
            rest(frame)
        return change
    out["strike"] = made(0.64, still, snap("r"), rate=50, events={"swing": [0.17]})
    out["strike_2"] = made(0.64, still, snap("l"), rate=50, events={"swing": [0.17]})

    def heavy(frame, t):
        """Both claws high, and then down on the ground before it."""
        up = keys([(0, 0), (0.38, 1), (0.48, 1), (0.60, 0)], t)
        down = keys([(0.46, 0), (0.60, 1), (0.80, 0.95), (1.12, 0)], t)
        for s, x in SIDES:
            crab.bend(frame, f"pincer.{s}", about(Z, x * (30 * up - 16 * down)))
            crab.bend(frame, f"arm.{s}", mul(about(Y, x * (10 * up + 44 * down)), about(Z, x * (46 * up - 34 * down))))
        frame.at = add(frame.at, (0.0, 0.16 * up - 0.10 * down, 0.10 * up - 0.24 * down))
        crab.bend(frame, "body", about(X, 17 * up - 19 * down))
        swell(frame, 1 + 0.07 * up - 0.07 * down)
        brows(frame, crab, max(up, down))
        mouth(frame, max(up, 0.6 * down))
        rest(frame)
    out["heavy"] = made(1.14, still, heavy, rate=50, events={"swing": [0.50]})

    def guard(frame, k, push=0.0):
        frame.at = add(frame.at, (0.0, -0.09 * k, 0.05 * k + 0.14 * push))
        for s, x in SIDES:
            crab.bend(frame, f"pincer.{s}", about(Z, x * -12 * k))
            crab.bend(frame, f"claw.{s}", about(Y, x * 38 * k))
            crab.bend(frame, f"arm.{s}", mul(about(Y, x * (46 * k - 12 * push)), about(Z, x * 4 * k)))
            frame.sizes[f"arm.{s}"] = (1 + 0.35 * k, 1, 1)
        crab.bend(frame, "body", about(X, 7 * push))
        brows(frame, crab, k)
        lid(frame, 1 - 0.35 * k - 0.4 * push)
        rest(frame)
    out["block"] = made(1.6, still, lambda f, t: (lift_(f, 0.012 * wave(t / 1.6)), guard(f, 1)), True)
    out["blocked"] = made(0.34, still, lambda f, t: guard(f, 1, keys([(0, 0), (0.05, 1), (0.34, 0)], t)), rate=50)

    # In the air ----------------------------------------------------------------------------------------------------
    def hang(frame, k, kick=0.0):
        """The legs are together, and not lower than where the ground will be."""
        for s, x in SIDES:
            for i in range(3):
                at = place(i, s, wide=1 - 0.16 * k)
                step_to(crab, frame, i, s, add(at, (0.0, k * (0.05 + 0.05 * kick * wave(0.33 * i + 0.25 * x)), 0.0)))

    def jump(frame, t):
        k = keys([(0, 0), (0.12, 1), (0.40, 1)], t)
        arms(crab, frame, 0, 30 * k, 0, 16 * k)
        swell(frame, 1 + 0.11 * keys([(0, -1), (0.08, 1), (0.4, 0.4)], t))
        mouth(frame, 0.5 * k)
        frame.at = add(frame.at, (0.0, 0.10 * k, 0.0))
        hang(frame, k)
    out["jump"] = made(0.4, still, jump, rate=50, events={"jump": [0.0]})
    air = out["jump"].frames[-1]

    def fall(frame, t):
        k = t / 0.5
        for s, x in SIDES:
            crab.bend(frame, f"arm.{s}", about(Z, x * (8 + 9 * wave(k + 0.1 * x))))
        crab.bend(frame, "body", about(Z, 2.5 * wave(k)))
        hang(frame, 1, wave(k))
    out["fall"] = made(0.5, air, fall, True)

    def land(frame, t):
        k = keys([(0, 1), (0.06, 1), (0.26, 0)], t)
        frame.at = add(frame.at, (0.0, -0.11 * k, 0.0))
        swell(frame, 1 - 0.15 * k)
        arms(crab, frame, 0, -14 * k)
        lid(frame, 1 - 0.4 * k)
        rest(frame)
    out["land"] = made(0.26, still, land, rate=50, events={"land": [0.0]})

    # What stops it -------------------------------------------------------------------------------------------------
    def hurt(frame, t):
        k = keys([(0, 0), (0.06, 1), (0.48, 0)], t)
        spring = math.exp(-5 * t) * wave(t * 3.4) * (1 - smooth(0.38, 0.48, t))
        frame.at = add(frame.at, (0.0, 0.05 * k, 0.17 * k))
        crab.bend(frame, "body", mul(about(X, 15 * k), about(Z, 9 * spring)))
        swell(frame, 1 - 0.13 * k + 0.10 * spring)
        arms(crab, frame, -26 * k, 24 * k, 0, 26 * k)
        brows(frame, crab, -k)
        lid(frame, 1 - 0.93 * smooth(0, 0.05, t) * (1 - smooth(0.28, 0.38, t)), 1 + 0.1 * k)
        mouth(frame, 0.9 * k)
        rest(frame)
    out["hurt"] = made(0.48, still, hurt, rate=50)

    g = 9.8 / SCALE

    def die(frame, t):
        hit = 0.46
        up = g * hit / 2
        high = max(0.0, up * t - g * t * t / 2)
        roll = 180 * smooth(0, hit, t)
        if t > hit:
            roll += 13 * math.exp(-4.5 * (t - hit)) * wave(1.7 * (t - hit))
        done = smooth(hit, hit + 0.75, t)
        kick = smooth(0, 0.1, t) * (1 - done)
        for s, x in SIDES:
            crab.bend(frame, f"pincer.{s}", about(Z, x * (26 * kick - 20 * done)))
            crab.bend(frame, f"arm.{s}", mul(about(Y, -x * 14), about(Z, x * (30 * kick - 6 * done))))
        crab.bend(frame, "body", about(Z, roll))
        frame.at = (0.0, still.at[1] * (1 - smooth(0, hit, t)) + 0.84 * smooth(0, hit, t) + high, 0.0)
        if t > hit:
            crab.lift(frame, max(0.0, 1.3 * (t - hit) - g * (t - hit) ** 2 / 2))
        squeeze = 0.12 * math.exp(-((t - hit - 0.03) / 0.05) ** 2)
        swell(frame, 1 - squeeze)
        # The legs kick, and then they fold over the belly.
        own = frame.turns["body"]
        for s, x in SIDES:
            for i in range(3):
                at = STANDS[i]
                wide = 1 - 0.30 * done
                up_ = 0.16 * kick * wave(4.2 * t + 0.33 * i + (0.5 if x > 0 else 0)) + 0.10 * kick + 0.02 * done
                goal = add(frame.at, turn(own, sub((x * at[0] * wide, up_, at[2] * (1 - 0.35 * done)), still.at)))
                step_to(crab, frame, i, s, goal)
                foot = f"foot.{s}" if i == 1 else f"tip_{i + 1}.{s}"
                frame.turns[foot] = frame.turns[f"leg_{i + 1}.{s}"]
        low = crab.lowest(frame)
        if t >= hit - 0.06 and low < 0 or t > hit + 0.4:
            crab.lift(frame, -low)
        brows(frame, crab, -1 * smooth(0, 0.1, t))
        lid(frame, keys([(0, 1), (0.05, 0.06), (hit, 0.06), (hit + 0.1, 1.15), (hit + 0.55, 1.0), (hit + 0.75, 0.06)], t))
        mouth(frame, keys([(0, 0), (0.05, 1), (hit + 0.1, 1), (hit + 0.7, 0.4)], t))
    out["die"] = made(1.4, still, die, rate=50)

    def squash(frame, t):
        """Somebody jumped on it."""
        tall = keys([(0, 1), (0.07, 0.17), (0.16, 0.30), (0.26, 0.16), (0.36, 0.20), (0.46, 0.18)], t)
        wide = keys([(0, 1), (0.07, 1.36), (0.16, 1.22), (0.26, 1.34), (0.36, 1.28), (0.46, 1.30)], t)
        k = smooth(0, 0.07, t)
        frame.at = add(frame.at, (0.0, -(FLOATS + 0.20) * k, 0.0))
        frame.sizes["shell"] = (wide, tall, wide)
        frame.shifts["shell"] = (0.0, 0.66 * (tall - 1) + 0.21 * k, 0.0)
        arms(crab, frame, 0, -10 * k, 0, 30 * k)
        lid(frame, 1.25, 1.15)
        mouth(frame, k)
        for s, x in SIDES:
            for i in range(3):
                step_to(crab, frame, i, s, place(i, s, wide=1 + 0.18 * k, dy=0.03 * k))
    out["squash"] = made(0.5, still, squash, rate=60)

    # Like a stone --------------------------------------------------------------------------------------------------
    def hide(frame, k, breath=0.0):
        """It pulls in its legs and lays the claws before its face."""
        frame.at = add(frame.at, (0.0, -(FLOATS + 0.02) * k, 0.0))
        swell(frame, 1 - 0.09 * k + breath)
        for s, x in SIDES:
            crab.bend(frame, f"pincer.{s}", about(Z, x * -18 * k))
            crab.bend(frame, f"claw.{s}", mul(about(Y, x * 44 * k), about(Z, x * -14 * k)))
            crab.bend(frame, f"arm.{s}", mul(about(Y, x * 38 * k), about(Z, x * -30 * k)))
        lid(frame, 1 - 0.94 * smooth(0.5, 1.0, k))
        brows(frame, crab, -0.4 * k)
        for s, x in SIDES:
            for i in range(3):
                step_to(crab, frame, i, s, place(i, s, wide=1 - 0.24 * k))
    out["sleep"] = made(1.0, still, lambda f, t: hide(f, smooth(0, 0.9, t)))
    out["sleeping"] = made(3.0, still, lambda f, t: hide(f, 1, 0.022 * wave(t / 3.0)), True)

    def rise(frame, t):
        """It jumps up with open claws. Good for a crab that somebody thought was a stone."""
        k = 1 - smooth(0.10, 0.26, t)
        hop = keys([(0.12, 0), (0.28, 1), (0.42, 0)], t)
        wide = keys([(0.10, 0), (0.26, 1), (0.50, 1), (0.72, 0)], t)
        hide(frame, k)
        for s, x in SIDES:
            crab.bend(frame, f"pincer.{s}", about(Z, x * 30 * wide))
            crab.bend(frame, f"arm.{s}", about(Z, x * 40 * wide))
        frame.at = add(frame.at, (0.0, 0.22 * hop, 0.0))
        swell(frame, 1 - 0.09 * k - 0.06 * math.exp(-((t - 0.08) / 0.05) ** 2) + 0.10 * hop)
        for s, x in SIDES:
            for i in range(3):
                step_to(crab, frame, i, s, place(i, s, wide=1 - 0.24 * k, dy=0.16 * hop))
        brows(frame, crab, wide)
        lid(frame, 0.06 + 0.94 * smooth(0.02, 0.14, t) + 0.2 * wide)
        mouth(frame, wide)
    out["rise"] = made(0.74, still, rise, rate=50)

    # Life ----------------------------------------------------------------------------------------------------------
    def taunt(frame, t):
        """High claws that snap twice."""
        k = keys([(0, 0), (0.22, 1), (1.0, 1), (1.24, 0)], t)
        shut = sum(math.exp(-((t - at) / 0.05) ** 2) for at in (0.42, 0.72))
        for s, x in SIDES:
            crab.bend(frame, f"pincer.{s}", about(Z, x * (30 * k - 52 * shut)))
            crab.bend(frame, f"arm.{s}", mul(about(Y, x * -8 * k), about(Z, x * (44 * k + 8 * shut))))
        frame.at = add(frame.at, (0.0, (0.09 + 0.05 * shut) * k, 0.0))
        crab.bend(frame, "body", mul(about(X, 9 * k), about(Z, 5 * k * wave(t / 0.6))))
        swell(frame, 1 + 0.05 * k + 0.04 * shut)
        brows(frame, crab, k)
        mouth(frame, k)
        rest(frame)
    out["taunt"] = made(1.26, still, taunt, rate=50)

    def look(frame, t):
        yaw = keys([(0, 0), (0.4, 20), (1.1, 20), (1.6, -20), (2.2, -20), (2.6, 0)], t)
        crab.bend(frame, "body", mul(about(Y, yaw), about(Z, -0.4 * yaw)))
        frame.at = add(frame.at, (-0.004 * yaw, 0.05 * smooth(0, 0.4, t) * (1 - smooth(2.2, 2.6, t)), 0.0))
        for s, x in SIDES:
            crab.bend(frame, f"brow.{s}", about(Z, x * -10 * max(0.0, x * yaw / 20)))
            crab.bend(frame, f"pincer.{s}", about(Z, x * 8 * wave(t / 1.3)))
        lid(frame, blink(t, 0.2, 1.35, 2.45))
        rest(frame)
    out["look"] = made(2.6, still, look)

    def dance(frame, t):
        """From one side to the other, with a claw up on each."""
        whole = 1.2
        k = t / whole
        sway = wave(k)
        frame.at = add(frame.at, (0.15 * sway, 0.05 * abs(wave(k)) - 0.05 * abs(math.cos(2 * math.pi * k)), 0.0))
        crab.bend(frame, "body", about(Z, -11 * sway))
        swell(frame, 1 + 0.06 * math.cos(4 * math.pi * k + math.pi))
        for s, x in SIDES:
            up = max(0.0, x * sway)
            crab.bend(frame, f"pincer.{s}", about(Z, x * (26 * wave(4 * k) * up + 6)))
            crab.bend(frame, f"arm.{s}", mul(about(Z, x * (46 * up - 14 * max(0.0, -x * sway))), about(Y, x * 12 * up)))
            for i in range(3):
                step_to(crab, frame, i, s, place(i, s, dy=0.13 * max(0.0, -x * sway) ** 2 * (1 if i != 1 else 0.6)))
        mouth(frame, 0.45 + 0.35 * wave(2 * k))
        lid(frame, 1 - 0.6 * math.exp(-((k - 0.5) / 0.05) ** 2))
    out["dance"] = made(1.2, still, dance, True, rate=50)
    return out


def lift_(frame, up):
    frame.at = add(frame.at, (0.0, up, 0.0))


if __name__ == "__main__":
    crab = Figure(sys.argv[1], BONES, SCALE)
    crab.rest["body"] = MIDDLE
    shape(crab)
    write(crab, "crab", COLORS, clips(crab), sys.argv[2], error=3)
