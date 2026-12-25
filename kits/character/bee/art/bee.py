"""Makes the bee out of "Bee" (CC0) for the tool `tidy`.

    python3 bee.py Bee.gltf OUT_FOLDER

New are the sting, larger wings on the back, light in the eyes, darker corners, a skeleton of its own, and all clips.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "robot", "art"))
from figure import *  # noqa: E402,F403

SCALE = 0.52
COLORS = {
    "fur": dict(color="#ffcb2e", rough=0.75),
    "stripes": dict(color="#2a211f", rough=0.7),
    "wings": dict(color="#dff2fa", rough=0.25),
    "eyes": dict(color="#15121a", rough=0.18),
    "white": dict(color="#ffffff", rough=0.4),
    "tongue": dict(color="#d8486a", rough=0.6),
}
ROLES = {"Main": "fur", "Main_2": "stripes", "Wings": "wings", "Teeth": "white", "Tongue": "tongue", "Eyes": "eyes"}
MIDDLE = (0.0, 0.76, 0.0)
WING, SHOULDER = (0.60, 0.707, 0.045), (0.42, 1.24, 0.12)
ROOT, KNEE = (0.33, 1.27, -0.42), (0.52, 1.62, -0.42)
SIDES = (("l", -1), ("r", 1))
BONES = [("body", "Head Body Head2 Head3 Wing1.L Wing2.L Wing1.R Wing2.R", None), ("mouth", "Mouth", "body"),
         ("teeth", (0.0, 0.65, -0.58), "body"),
         ("eyes", (0.0, 0.83, -0.48), "body"), ("sting", (0.0, 0.70, 0.62), "body")]
for S, X_ in SIDES:
    BONES += [(f"wing.{S}", (X_ * SHOULDER[0], *SHOULDER[1:]), "body"), (f"antenna.{S}", (X_ * ROOT[0], *ROOT[1:]), "body"),
              (f"antenna_tip.{S}", (X_ * KNEE[0], *KNEE[1:]), f"antenna.{S}")]
FLIES = 0.36  # So high it is above the ground when it hovers.
BEAT = 0.08


def shape(bee):
    for material, _, piece in bee.parts():
        role, (low, high) = ROLES[material], box(piece)
        x = 1 if low[0] > 0 else -1
        s = "r" if x > 0 else "l"
        if role == "wings":
            # Larger, higher, and turned to the back.
            def moved(p):
                d = sub(p, (x * WING[0], *WING[1:]))
                d = turn(mul(about(Y, -16 * x), about(Z, 14 * x)), (1.55 * d[0], 1.3 * d[1], 1.6 * d[2]))
                return add((x * SHOULDER[0], *SHOULDER[1:]), d)
            piece = [tuple((moved(p), {f"wing.{s}": 1.0}) for p, _ in tri) for tri in piece]
        elif role == "stripes" and low[1] > 1.2:
            def bones(p):
                k = smooth(1.40, 1.72, p[1])
                return {b: w for b, w in ((f"antenna.{s}", 1 - k), (f"antenna_tip.{s}", k)) if w > 0}
            piece = [tuple((p, bones(p)) for p, _ in tri) for tri in piece]
        elif material in ("Teeth", "Eyes"):
            piece = [tuple((p, {material.lower(): 1.0}) for p, _ in tri) for tri in piece]
        bee.add(role, piece, crease=60 if role != "wings" else 40)
    for _, x in SIDES:
        bee.shine("white", "eyes", (0.45 * x, 0.83, -0.48), (0.20, 0.28, 0.20), [(-0.045, 0.13, 0.066), (0.025, -0.09, 0.030)])
    rows = [(0.150, -0.06, 1, 0.3), (0.125, 0.03, 1, 0.5), (0.078, 0.14, 1, 0.45), (0.030, 0.26, 1, 0.4), (0.0, 0.34, 0.6, 1)]
    bee.solid("stripes", "sting", bee.rest["sting"], Z, Y, rows, parts=12)
    bee.shade(("fur", "stripes", "wings"), reach=0.20, dark=0.62, low=0.88)


def beat(bee, frame, t, high=1.0, much=1.0, fold=0.0):
    """The wings, `high` above the back. Before the body is turned."""
    k = t / BEAT
    for s, x in SIDES:
        q = about(Z, x * (much * 38 * wave(k) + 16 * high))
        q = mul(q, about(X, much * 20 * wave(k + 0.25)))
        if fold:
            q = slerp(q, mul(about(Y, -58 * x), about(Z, -30 * x)), fold)
        bee.bend(frame, f"wing.{s}", q)


def feel(bee, frame, t, back_=0.0, much=1.0, out=0.0):
    """The antennae swing after the body."""
    for k, (s, x) in enumerate(SIDES):
        bee.bend(frame, f"antenna.{s}", mul(about(X, back_ + much * 6 * wave(t + 0.13 * k)), about(Z, -x * out)))
        bee.bend(frame, f"antenna_tip.{s}", about(X, 0.8 * back_ + much * 9 * wave(t - 0.16 + 0.13 * k)))


def lid(frame, open_, wide=1.0):
    frame.sizes["eyes"] = (wide, max(0.05, open_), wide)


def mouth(frame, open_):
    """0 is a small smile, 1 a wide open mouth."""
    shut = 1 - open_
    frame.shifts["mouth"] = (0.0, 0.215 * shut, 0.010 * shut)
    frame.shifts["teeth"] = (0.0, 0.10 * max(0.0, shut), 0.10 * smooth(0.5, 1.0, shut))


def swell(frame, tall):
    """Taller and thinner, or lower and wider."""
    wide = 1 / math.sqrt(tall)
    frame.sizes["body"] = (wide, tall, wide)


def blink(t, *times):
    return 1 - max(math.exp(-((t - at) / 0.045) ** 2) for at in times)


def clips(bee):
    out = {}
    still = bee.still()
    still.at = add(MIDDLE, (0.0, FLIES, 0.0))
    mouth(still, 0.0)
    whole = 2.4

    def bob(frame, t, much=1.0):
        k = t / whole
        frame.at = add(frame.at, (0.035 * wave(k + 0.1) * much, 0.075 * wave(2 * k) * much, 0.020 * wave(2 * k + 0.3) * much))
        bee.bend(frame, "body", mul(about(X, 3.5 * wave(2 * k + 0.2) * much), about(Z, 4.0 * wave(k + 0.35) * much)))
        swell(frame, 1 + 0.025 * wave(2 * k + 0.55) * much)
        lid(frame, blink(t, 0.75, 1.9, 2.05))

    def hover(frame, t):
        beat(bee, frame, t)
        feel(bee, frame, 2 * t / whole)
        bee.bend(frame, "sting", about(X, 7 * wave(2 * t / whole + 0.4)))
        bob(frame, t)
    out["hover"] = made(whole, still, hover, True, rate=50)

    def flying(pitch, back_):
        def change(frame, t):
            beat(bee, frame, t, 0.4)
            feel(bee, frame, 4 * t / whole, back_, 0.7)
            bee.bend(frame, "sting", about(X, -0.5 * pitch))
            bob(frame, t, 0.5)
            bee.bend(frame, "body", about(X, pitch))
            mouth(frame, 0.25 if pitch < 0 else 0.0)
        return change
    out["fly"] = made(whole, still, flying(-20, 34), True, rate=50)
    out["fly_back"] = made(whole, still, flying(14, -16), True, rate=50)

    bare = bee.still()

    def leaning(way):
        def change(frame, t):
            k = way * t / 0.1
            bee.bend(frame, "body", about(Z, -20 * k))
            for s, _ in SIDES:
                bee.bend(frame, f"antenna.{s}", about(Z, 12 * k))
        return change
    out["lean_left"], out["lean_none"], out["lean_right"] = (made(0.1, bare, leaning(way)) for way in (-1, 0, 1))

    # Blows ---------------------------------------------------------------------------------------------------------
    def strike(frame, t):
        k = keys([(0, 0), (0.17, -1), (0.27, 1), (0.36, 0.95), (0.62, 0)], t)
        beat(bee, frame, t, 1.0 - 0.8 * max(0, k))
        feel(bee, frame, 0, 30 * k, 0)
        frame.at = add(frame.at, (0.0, 0.10 * max(0, -k), -0.62 * k if k > 0 else -0.30 * k))
        bee.bend(frame, "body", about(X, keys([(0, 0), (0.17, 22), (0.27, -16), (0.36, -10), (0.62, 0)], t)))
        swell(frame, 1 + 0.10 * max(0, -k) - 0.08 * max(0, k))
        mouth(frame, keys([(0, 0), (0.15, 1.15), (0.26, 1.15), (0.31, -0.05), (0.38, 0.5), (0.44, 0)], t))
        lid(frame, 1 - 0.45 * abs(k), 1.0)
    out["strike"] = made(0.64, still, strike, rate=50, events={"swing": [0.17]})

    def thrust(frame, t):
        """It turns its sting to the front, below itself, and thrusts."""
        k = keys([(0, 0), (0.34, 1), (0.40, 1), (0.56, 1), (0.90, 0)], t)
        go = keys([(0, 0), (0.34, -0.45), (0.38, -0.45), (0.46, 1), (0.58, 0.9), (0.90, 0)], t)
        beat(bee, frame, t, 1.0)
        feel(bee, frame, 0, 20 * k - 25 * max(0, go), 0)
        frame.sizes["sting"] = (1, 1, 1 + 0.55 * smooth(0.1, 0.34, t) * (1 - smooth(0.62, 0.9, t)))
        bee.bend(frame, "sting", about(X, -18 * k))
        frame.at = add(frame.at, (0.0, 0.42 * k - 0.12 * max(0, go), -0.62 * go))
        bee.bend(frame, "body", about(X, 96 * k + 40 * go * k))
        swell(frame, 1 + 0.05 * go)
        lid(frame, 1 - 0.45 * k)
        mouth(frame, 0.5 * k)
    out["thrust"] = made(0.92, still, thrust, rate=50, events={"swing": [0.38]})

    # What stops it -------------------------------------------------------------------------------------------------
    def hurt(frame, t):
        k = keys([(0, 0), (0.06, 1), (0.5, 0)], t)
        spring = math.exp(-5 * t) * wave(t * 3.4) * (1 - smooth(0.4, 0.5, t))
        beat(bee, frame, t, 1 + k)
        feel(bee, frame, 0, -45 * spring, 0, 25 * k)
        frame.at = add(frame.at, (0.0, -0.06 * k, 0.26 * k))
        bee.bend(frame, "body", mul(about(X, 26 * k), about(Z, 20 * spring)))
        swell(frame, 1 - 0.16 * k + 0.12 * spring)
        lid(frame, 1 - 0.93 * smooth(0, 0.05, t) * (1 - smooth(0.30, 0.40, t)), 1 + 0.12 * k)
        mouth(frame, 0.9 * k)
    out["hurt"] = made(0.5, still, hurt, rate=50)

    def hurt_hard(frame, t):
        k = keys([(0, 0), (0.08, 1), (0.95, 0)], t)
        spin = 720 * (1 - (1 - min(1.0, t / 0.9)) ** 2.2)
        beat(bee, frame, t, 1.6 * k + 1 - k)
        feel(bee, frame, 0, 0, 0, 45 * k)
        frame.at = add(frame.at, (0.0, -0.16 * k, 0.32 * k))
        bee.bend(frame, "body", mul(about(X, 16 * k), mul(about(Y, spin), about(Z, 16 * k))))
        swell(frame, 1 - 0.10 * k)
        lid(frame, keys([(0, 1), (0.05, 0.06), (0.72, 0.06), (0.85, 1)], t))
        mouth(frame, 0.8 * k)
    out["hurt_hard"] = made(1.0, still, hurt_hard, rate=50)

    g, hit = 9.8 / SCALE, 0.34

    def die(frame, t):
        """It tumbles, falls on its back and stays there with the antennae on the ground."""
        flap = 1 - smooth(0, 0.22, t)
        beat(bee, frame, t, 1.2 * flap, flap)
        rest = smooth(hit - 0.05, hit + 0.30, t)
        for s, x in SIDES:
            bee.bend(frame, f"wing.{s}", about(X, 80 * rest))
            bee.bend(frame, f"antenna.{s}", mul(about(Z, -x * 30 * rest), about(X, 14 * rest + 40 * math.exp(-((t - hit) / 0.08) ** 2))))
            bee.bend(frame, f"antenna_tip.{s}", about(Z, -x * 22 * rest))
        frame.shifts["sting"] = (0.0, 0.0, -0.36 * smooth(hit - 0.08, hit, t))
        nod = keys([(0, 0), (0.05, 18), (hit, 78), (hit + 0.16, 104), (hit + 0.34, 84), (hit + 0.5, 90)], t)
        roll = 10 * math.exp(-4 * max(0, t - hit)) * wave(1.5 * (t - hit)) * smooth(0.0, hit, t)
        bee.bend(frame, "body", mul(about(Y, 14 * smooth(0, hit, t)), mul(about(Z, roll), about(X, nod))))
        fall = min(1.0, t / hit)
        frame.at = (0.0, still.at[1] + 0.12 * math.sin(math.pi * min(1, 1.4 * fall)) - 0.36 * fall ** 2, 0.18 * smooth(0, 0.8, t))
        low = bee.lowest(frame, ["body", "mouth"])
        if t >= hit:
            hop = max(0.0, 1.55 * (t - hit) - g * (t - hit) ** 2 / 2)
            bee.lift(frame, hop - low)
        elif low < 0:
            bee.lift(frame, -low)
        for s, x in SIDES:
            for angle in range(24, -30, -2):
                test = frame.copy()
                bee.bend(test, f"wing.{s}", about(Z, -x * angle * rest))
                if bee.lowest(test, [f"wing.{s}"]) > 0.01:
                    break
            frame.turns[f"wing.{s}"] = test.turns[f"wing.{s}"]
        lid(frame, keys([(0, 1), (0.05, 0.06), (hit, 0.06), (hit + 0.1, 1.15), (hit + 0.42, 1.0), (hit + 0.62, 0.06)], t))
        mouth(frame, keys([(0, 0), (0.05, 1), (hit + 0.1, 1), (hit + 0.5, 0.45)], t))
    out["die"] = made(1.2, still, die, rate=50)

    def squash(frame, t):
        """Somebody jumped on it."""
        tall = keys([(0, 1), (0.07, 0.16), (0.16, 0.30), (0.26, 0.15), (0.36, 0.19), (0.46, 0.17)], t)
        wide = keys([(0, 1), (0.07, 1.42), (0.16, 1.24), (0.26, 1.40), (0.36, 1.32), (0.46, 1.35)], t)
        beat(bee, frame, t, 1, 1 - smooth(0, 0.1, t))
        for s, x in SIDES:
            bee.bend(frame, f"antenna.{s}", about(Z, -x * 34 * smooth(0, 0.1, t)))
        frame.sizes["body"] = (wide, tall, wide)
        frame.at = add(MIDDLE, (0.0, FLIES * (1 - smooth(0, 0.07, t)) - 0.70 * (1 - tall), 0.0))
        lid(frame, 1.25, 1.15)
        mouth(frame, smooth(0, 0.05, t))
    out["squash"] = made(0.5, still, squash, rate=60)

    # On the ground -------------------------------------------------------------------------------------------------
    def down(frame, k, off, t):
        beat(bee, frame, t, 1 - off, 1 - off, off)
        for s, x in SIDES:
            bee.bend(frame, f"antenna.{s}", mul(about(X, -16 * off), about(Z, -12 * x * off)))
            bee.bend(frame, f"antenna_tip.{s}", about(X, -30 * off))
        bee.bend(frame, "sting", about(X, -14 * off))
        frame.at = add(frame.at, (0.0, -FLIES * k, 0.0))
        lid(frame, 1 - 0.94 * off)

    def sleep(frame, t):
        k = smooth(0.0, 0.7, t)
        down(frame, k, smooth(0.8, 1.3, t), t)
        swell(frame, 1 - 0.13 * math.exp(-((t - 0.72) / 0.09) ** 2) - 0.05 * smooth(0.9, 1.4, t))
        frame.at = add(frame.at, (0.0, -0.74 * (1 - frame.sizes["body"][1]) * k, 0.0))
    out["sleep"] = made(1.44, still, sleep, rate=50)

    def sleeping(frame, t):
        down(frame, 1, 1, 0)
        swell(frame, 0.95 + 0.035 * wave(t / 2.8))
        frame.at = add(frame.at, (0.0, -0.74 * (1 - frame.sizes["body"][1]), 0.0))
        for s, x in SIDES:
            bee.bend(frame, f"antenna_tip.{s}", about(X, 5 * wave(t / 2.8 - 0.2)))
    out["sleeping"] = made(2.8, still, sleeping, True)

    def rise(frame, t):
        k = smooth(0.40, 0.95, t)
        down(frame, 1 - k, 1 - smooth(0.05, 0.35, t), t)
        swell(frame, 0.95 + 0.05 * k - 0.10 * math.exp(-((t - 0.38) / 0.08) ** 2))
        frame.at = add(frame.at, (0.0, -0.74 * (1 - frame.sizes["body"][1]) * (1 - k), 0.0))
    out["rise"] = made(0.96, still, rise, rate=50)

    # Life ----------------------------------------------------------------------------------------------------------
    def look(frame, t):
        k = t * whole / 2.8
        beat(bee, frame, t)
        yaw = keys([(0, 0), (0.45, 42), (1.15, 42), (1.7, -42), (2.35, -42), (2.8, 0)], t)
        feel(bee, frame, 3 * t / 2.8, -14 * smooth(0, 0.4, t) * (1 - smooth(2.4, 2.8, t)), 1.6)
        bob(frame, k, 0.8)
        bee.bend(frame, "body", mul(about(Y, yaw), about(Z, -0.25 * yaw)))
        lid(frame, blink(t, 0.25, 1.4, 2.6))
    out["look"] = made(2.8, still, look, rate=50)

    def eat(frame, t):
        """It dips its mouth into a flower that is before it, three times."""
        k = smooth(0, 0.4, t) * (1 - smooth(2.0, 2.4, t))
        sip = k * (0.5 - 0.5 * math.cos(2 * math.pi * t / 0.6))
        beat(bee, frame, t, 1.4)
        feel(bee, frame, t / 0.6, 12 * k, 1.2)
        frame.at = add(frame.at, (0.0, -0.10 * k - 0.05 * sip, -0.16 * k - 0.10 * sip))
        bee.bend(frame, "sting", about(X, 18 * sip))
        bee.bend(frame, "body", about(X, -30 * k - 9 * sip))
        swell(frame, 1 + 0.05 * sip)
        mouth(frame, 0.75 * k * (1 - 0.6 * sip))
        lid(frame, 1 - 0.6 * k)
    out["eat"] = made(2.4, still, eat, rate=50)

    def cheer(frame, t):
        """The dance of the bees: an eight, and the tail wags."""
        whole_, k = 1.92, smooth(0, 0.2, t) * (1 - smooth(1.7, 1.92, t))
        beat(bee, frame, t, 1.3)
        feel(bee, frame, t / 0.24, 0, 2.2 * k)
        bee.bend(frame, "sting", about(Y, 26 * k * wave(t / 0.16)))
        frame.at = add(frame.at, (0.34 * wave(t / whole_), 0.16 * wave(2 * t / whole_) + 0.10 * k, 0.0))
        bee.bend(frame, "body", mul(about(Z, -22 * math.cos(2 * math.pi * t / whole_) * k), about(Y, 13 * k * wave(t / 0.16))))
        mouth(frame, 0.7 * k)
        lid(frame, 1 - 0.7 * k * (0.5 - 0.5 * math.cos(2 * math.pi * t / 0.96)))
    out["cheer"] = made(1.92, still, cheer, rate=50)
    return out


if __name__ == "__main__":
    bee = Figure(sys.argv[1], BONES, SCALE)
    bee.rest["body"] = MIDDLE
    shape(bee)
    write(bee, "bee", COLORS, clips(bee), sys.argv[2], error=1.5)
