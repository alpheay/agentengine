"""Makes the drone out of "Enemy_Flying_Gun" (CC0) for the tool `tidy`.

    python3 drone.py Enemy_Flying_Gun.gltf OUT_FOLDER

New are an eye that shines, moves and shuts, a jet below, a place for shots at the end of the gun, darker corners, and
all clips but the one with the claws.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "robot", "art"))
from figure import *  # noqa: E402,F403

SCALE = 1.5
COLORS = {
    "paint": dict(color="#f28a1f", rough=0.42),
    "shell": dict(color="#dfe5ec", rough=0.42),
    "metal": dict(color="#7f8a9a", rough=0.42, metal=0.35),
    "dark": dict(color="#2a303a", rough=0.35),
    "glass": dict(color="#0b0d12", rough=0.12),
    "glow": dict(color="#ff3b22", rough=0.5, light=2.0),
}
ROLES = {"Main": "paint", "Material.001": "paint", "Material.004": "shell", "Material.002": "shell", "Main2": "shell",
         "Edge": "metal", "LightGrey": "metal", "Grey": "dark", "Material.003": "glass"}
BONES = [("body", "Head", None), ("eye", "Eye", "body"), ("gun", "Gun", "body")]
for S, s in (("L", "l"), ("R", "r")):
    BONES += [(f"shoulder.{s}", f"Shoulder.{S}", "body"), (f"upper_arm.{s}", f"UpperArm.{S}", f"shoulder.{s}"),
              (f"forearm.{s}", f"LowerArm.{S}", f"upper_arm.{s}"), (f"hand.{s}", f"Hand.{S}", f"forearm.{s}")]
ARMS = ("l", "r")


def shape(drone):
    for material, mesh, piece in drone.parts():
        if material == "Material":
            continue  # The red disc of the old eye.
        role = ROLES[material]
        if role == "glass":
            piece = [tuple((p, {"body": 1.0}) for p, _ in tri) for tri in piece]
        if any("gun" in bones for tri in piece for _, bones in tri):
            # A gun of the right size for its body.
            at = drone.rest["gun"]
            piece = [tuple((add(at, tuple(k * x for k, x in zip((0.85, 0.85, 0.70), sub(p, at)))), b) for p, b in tri) for tri in piece]
        drone.add(role, piece, crease=42)
        if any(bone.endswith(".l") for bone in piece[0][0][1]):
            # The artist has made only one of the arms.
            drone.add(role, [tuple((mirrored(drone, p, b), {n[:-1] + "r": w for n, w in b.items()}) for p, b in reversed(tri))
                             for tri in piece], crease=42)
    for x in (-1, 1):
        drone.solid("metal", "body", (0.19 * x, 0.52, 0.03), by(X, x), Y, [(0.042, 0.0, 1, 0), (0.042, 0.03, 1, 0), (0.030, 0.035, 1, 0),
                                                                           (0.030, 0.16, 1, 0)], parts=12)
    eye = drone.rest["eye"]
    front = add(eye, (0.0, 0.0, 0.012))
    drone.solid("glass", "body", front, by(Z, -1), Y, dome(0.104, 0.45, rows=6), parts=22)
    drone.solid("glow", "eye", add(front, (0.0, 0.0, -0.036)), by(Z, -1), Y, dome(0.046, 0.5, rows=4), parts=16)
    drone.solid("glow", "eye", front, by(Z, -1), Y, ring(0.066, 0.076, 0.026, 0.043), parts=24)
    low = (0.0, drone.rest["body"][1] - 0.142, 0.0)
    drone.solid("metal", "body", low, by(Y, -1), Z, ring(0.058, 0.098, -0.04, 0.032), parts=18)
    drone.solid("glow", "body", add(low, (0.0, -0.008, 0.0)), by(Y, -1), Z, dome(0.060, 0.3, rows=2), parts=18)
    drone.shade(("paint", "shell", "metal", "dark"), reach=0.10, low=0.85)
    drone.slots["jet"] = ("body", add(low, (0.0, -0.03, 0.0)), about(X, -90))
    points = [c[0] for role in ("metal", "dark") for c in drone.surfaces[role] if "gun" in c[3]]
    end = min(p[2] for p in points)
    tip = [p for p in points if p[2] < end + 0.01]
    drone.slots["muzzle"] = ("gun", (0.0, sum(p[1] for p in tip) / len(tip), end), ONE)


def mirrored(drone, p, bones):
    """A point of the left arm for the right one."""
    bone = max(bones, key=bones.get)
    d = sub(p, drone.rest[bone])
    return add(drone.rest[bone[:-1] + "r"], (-d[0], d[1], d[2]))


def lid(frame, open_, wide=1.0):
    frame.sizes["eye"] = (wide, max(0.03, open_), 1.0)


def gaze(frame, x, y):
    frame.shifts["eye"] = (0.022 * x, 0.022 * y, 0.006 * (abs(x) + abs(y)))


def hang(drone, frame, t, much=1.0, back_=0.0):
    """The arms hang from the body and swing a little."""
    for k, s in enumerate(ARMS):
        x = -1 if s == "l" else 1
        drone.bend(frame, f"upper_arm.{s}", about(X, -back_ + much * 5 * wave(t + 0.1 * k)))
        drone.bend(frame, f"forearm.{s}", about(X, -0.7 * back_ + much * 7 * wave(t - 0.12 + 0.1 * k)))
        drone.bend(frame, f"hand.{s}", mul(about(X, -0.4 * back_ + much * 9 * wave(t - 0.24)), about(Z, x * much * 4 * wave(t - 0.3))))


def clips(drone):
    out = {}
    still = drone.frames("Idle")[0][0]
    still.sizes.clear()
    for name in ("body", "eye", "gun"):
        drone.bend(still, name, back(still.turns[name]))
    still.shifts.pop("eye", None), still.shifts.pop("gun", None)
    still.at = drone.rest["body"]
    whole = 2.4

    def bob(frame, t, much=1.0):
        k = t / whole
        frame.at = add(frame.at, (0.010 * wave(k + 0.1) * much, 0.022 * wave(2 * k) * much, 0.0))
        drone.bend(frame, "body", mul(about(X, 1.4 * wave(2 * k + 0.2) * much), about(Z, 2.0 * wave(k + 0.3) * much)))
        shut = max(math.exp(-((t - at) / 0.05) ** 2) for at in (0.7, 0.92, 2.0))
        lid(frame, 1 - 0.97 * shut)

    def hover(frame, t):
        bob(frame, t)
        hang(drone, frame, 2 * t / whole)
        gaze(frame, keys([(0, 0), (0.7, 0), (0.8, 0.9), (1.3, 0.9), (1.4, -0.9), (1.95, -0.9), (2.05, 0)], t), 0)
        drone.bend(frame, "gun", about(Y, keys([(0, 0), (0.85, 0), (1.1, -5), (1.45, -5), (1.75, 5), (2.0, 5), (2.3, 0)], t)))
    out["hover"] = made(whole, still, hover, True)

    def flying(pitch, back_):
        def change(frame, t):
            bob(frame, t, 0.6)
            drone.bend(frame, "body", about(X, pitch))
            drone.bend(frame, "gun", about(X, -0.65 * pitch))
            hang(drone, frame, 4 * t / whole, 0.6, back_)
            gaze(frame, 0, -0.02 * pitch)
        return change
    out["fly"] = made(whole, still, flying(-24, 30), True)
    out["fly_back"] = made(whole, still, flying(13, -22), True)

    bare = drone.still()

    def leaning(way):
        def change(frame, t):
            k = way * t / 0.1
            drone.bend(frame, "body", about(Z, -21 * k))
            drone.bend(frame, "gun", about(Z, 13 * k))
            for s in ARMS:
                drone.bend(frame, f"upper_arm.{s}", about(Z, -10 * k))
        return change
    out["lean_left"], out["lean_none"], out["lean_right"] = (made(0.1, bare, leaning(way)) for way in (-1, 0, 1))

    # On top of whatever it does, so that it can shoot in a curve. --------------------------------------------------
    def shoot(frame, t):
        k = keys([(0, 0), (0.035, 1), (0.30, 0)], t)
        frame.shifts["gun"] = (0.0, 0.0, 0.085 * k)
        drone.bend(frame, "gun", about(X, 7 * k))
        drone.bend(frame, "body", about(X, 5 * keys([(0, 0), (0.06, 1), (0.3, 0)], t)))
        lid(frame, 1 - 0.55 * k, 1 + 0.15 * k)
    out["shoot"] = made(0.3, bare, shoot, rate=60)

    def charge(frame, t):
        k = smooth(0, 0.7, t)
        shake = 1.3 * k * wave(t * 15)
        frame.shifts["gun"] = (0.004 * shake, 0.0, 0.045 * k)
        drone.bend(frame, "gun", about(X, 0.5 * shake))
        lid(frame, 1 + 0.45 * k + 0.05 * shake, 1 + 0.45 * k + 0.05 * shake)
    out["charge"] = made(0.8, bare, charge, rate=60)

    # What stops it -------------------------------------------------------------------------------------------------
    grab, step = drone.frames("Attack")
    for frame in grab:
        for side in ARMS:
            frame.shifts.pop(f"shoulder.{side}", None)  # They stay on their axles.
    fade_in(grab, still)
    out["strike"] = Clip(grab, step)

    def hurt(frame, t):
        k = keys([(0, 0), (0.05, 1), (0.5, 0)], t)
        spring = math.exp(-5 * t) * wave(t * 3.4) * (1 - smooth(0.4, 0.5, t))
        frame.at = add(frame.at, (0.0, -0.05 * k, 0.12 * k))
        drone.bend(frame, "body", mul(about(X, 24 * spring), about(Z, 17 * spring)))
        drone.bend(frame, "gun", about(Y, 24 * spring))
        for s, x in (("l", -1), ("r", 1)):
            drone.bend(frame, f"upper_arm.{s}", mul(about(Z, 30 * k * x), about(X, 25 * k)))
        lid(frame, 1 - 0.9 * smooth(0, 0.05, t) * (1 - smooth(0.25, 0.35, t)))
    out["hurt"] = made(0.5, still, hurt, rate=60)

    def hurt_hard(frame, t):
        k = keys([(0, 0), (0.08, 1), (0.95, 0)], t)
        spin = 360 * (1 - (1 - min(1.0, t / 0.85)) ** 2.2)
        frame.at = add(frame.at, (0.0, -0.10 * k, 0.16 * k))
        drone.bend(frame, "body", mul(about(Y, spin), mul(about(X, 26 * k), about(Z, 14 * k * wave(t * 3)))))
        for s, x in (("l", -1), ("r", 1)):
            drone.bend(frame, f"upper_arm.{s}", turned_by(frame, about(Z, 62 * k * x)))
        lid(frame, keys([(0, 1), (0.05, 0.05), (0.5, 0.05), (0.55, 0.8), (0.62, 0.1), (0.75, 0.1), (0.85, 1)], t))
    out["hurt_hard"] = made(1.0, still, hurt_hard, rate=60)

    g = 9.8 / SCALE
    hit = 0.45  # When it reaches the ground.

    def die(frame, t):
        fall = min(1.0, t / hit)
        spin = 200 * smooth(0, 1.1 * hit, t)
        start = still.at
        low = 0.245
        height = start[1] - (start[1] - low) * fall ** 2
        if t > hit:
            height = low + max(0.0, 1.0 * (t - hit) - g * (t - hit) ** 2 / 2)
        frame.at = (0.0, height, 0.10 * smooth(0, 1, t))
        roll = keys([(0, 0), (0.10, -14), (0.22, 12), (hit, 34), (hit + 0.3, 46), (hit + 0.6, 40)], t)
        nod = keys([(0, 0), (0.06, 16), (hit, -14), (hit + 0.35, -30), (hit + 0.7, -26)], t)
        drone.bend(frame, "body", mul(about(Y, spin), mul(about(Z, roll), about(X, nod))))
        for s, x in (("l", -1), ("r", 1)):
            drone.bend(frame, f"upper_arm.{s}", turned_by(frame, about(Z, 45 * x * keys([(0, 0), (0.1, 1), (hit, 0.8), (hit + 0.2, 0.2)], t))))
        # The gun and an arm break off where it hits.
        if t > hit:
            at = drone.solve(frame)[1]
            base = parts.setdefault("gun", (at["gun"], frame.turns["gun"]))
            drone.put(frame, "gun", thrown(base[0], (-1.3, 1.5, 0.5), hit, 0.075, t, g),
                      slerp(base[1], mul(about(Y, 205), about(Z, 84)), smooth(hit, hit + 0.55, t)))
            base = parts.setdefault("arm", (at["shoulder.l"], frame.turns["shoulder.l"]))
            drone.put(frame, "shoulder.l", thrown(base[0], (1.5, 1.1, -0.6), hit, 0.10, t, g),
                      slerp(base[1], mul(about(X, 80), about(Y, 40)), smooth(hit, hit + 0.45, t)))
        on = keys([(0, 1), (0.04, 0.05), (0.14, 0.8), (0.20, 0.1), (0.3, 1.0), (hit, 0.1), (hit + 0.2, 0.7),
                   (hit + 0.28, 0.05), (hit + 0.5, 0.45), (hit + 0.62, 0.03)], t)
        lid(frame, on, 1.0 if t < hit + 0.6 else 0.03)
        if t >= hit + 0.6:
            frame.shifts["eye"] = (0.0, 0.0, 0.06)
        for bone, own in (("body", ["body"]), ("hand.r", ["hand.r", "forearm.r", "upper_arm.r", "shoulder.r"])):
            low_ = drone.lowest(frame, own)
            if low_ < 0 and bone == "body":
                frame.at = add(frame.at, (0.0, -low_, 0.0))
            elif low_ < 0:
                for angle in range(0, 120, 4):
                    test = frame.copy()
                    drone.bend(test, "upper_arm.r", about(Z, angle))
                    if drone.lowest(test, own) >= 0:
                        break
                drone.bend(frame, "upper_arm.r", about(Z, angle))
        for own in ("gun", "shoulder.l"):
            low_ = drone.lowest(frame, drone.below(own))
            if t > hit and low_ < 0:
                frame.shifts[own] = add(frame.shifts[own], turn(back(frame.turns["body"]), (0.0, -low_, 0.0)))
    parts = {}
    out["die"] = made(1.5, still, die, rate=60)

    # On the ground, switched off, and up again ---------------------------------------------------------------------
    def down(frame, k, off):
        frame.at = add(frame.at, (0.0, (0.262 - still.at[1]) * k, 0.0))
        drone.bend(frame, "body", about(X, -9 * off))
        drone.bend(frame, "gun", about(X, -14 * off))
        for s, x in (("l", -1), ("r", 1)):
            drone.bend(frame, f"upper_arm.{s}", about(Z, 62 * x * k))
            drone.bend(frame, f"forearm.{s}", about(X, -30 * k))
        lid(frame, 1 - 0.97 * off)
        gaze(frame, 0, -off)

    def sleep(frame, t):
        down(frame, smooth(0.0, 0.75, t) + 0.05 * math.exp(-((t - 0.8) / 0.08) ** 2), smooth(0.8, 1.3, t))
    out["sleep"] = made(1.4, still, sleep)
    asleep = out["sleep"].frames[-1]
    out["sleeping"] = made(3.0, asleep, lambda f, t: lid(f, 0.03 + 0.14 * max(0.0, wave(t / 3.0))), True)
    out["rise"] = made(1.0, still, lambda f, t: down(f, 1 - smooth(0.35, 1.0, t), 1 - smooth(0.0, 0.3, t)))

    # Talk ----------------------------------------------------------------------------------------------------------
    def scan(frame, t):
        bob(frame, t * whole / 3.0, 0.7)
        yaw = keys([(0, 0), (0.5, 55), (1.2, 55), (1.9, -55), (2.5, -55), (3.0, 0)], t)
        drone.bend(frame, "body", mul(about(Y, yaw), about(X, keys([(0, 0), (0.4, -8), (2.6, -8), (3.0, 0)], t))))
        gaze(frame, keys([(0, 0), (0.15, -1), (0.5, 0), (1.2, 0), (1.35, 1), (1.9, 0), (2.5, 0), (2.6, -1), (3.0, 0)], t), 0)
        hang(drone, frame, 2 * t / 3.0, 0.8)
    out["look"] = made(3.0, still, scan)

    def yes(frame, t):
        k = smooth(0, 0.1, t) * (1 - smooth(0.8, 0.95, t))
        drone.bend(frame, "body", about(X, 17 * k * wave(t * 2.4)))
        hang(drone, frame, t * 2.4, 1.6 * k)
        lid(frame, 1 + 0.15 * k, 1 + 0.15 * k)
    out["yes"] = made(0.95, still, yes)

    def no(frame, t):
        k = smooth(0, 0.1, t) * (1 - smooth(0.8, 0.95, t))
        drone.bend(frame, "body", about(Y, 24 * k * wave(t * 2.4)))
        hang(drone, frame, t * 2.4 + 0.2, 1.4 * k)
        lid(frame, 1 - 0.45 * k)
    out["no"] = made(0.95, still, no)

    def cheer(frame, t):
        k = smooth(0, 1, t / 0.9)
        frame.at = add(frame.at, (0.16 * wave(k), 0.24 * math.sin(math.pi * k), 0.0))
        drone.bend(frame, "body", about(Z, -360 * k))
        for s, x in (("l", -1), ("r", 1)):
            drone.bend(frame, f"upper_arm.{s}", turned_by(frame, about(Z, 40 * x * math.sin(math.pi * k))))
        lid(frame, 1.2, 1.2)
        if t < 0.05 or t > 0.95:
            lid(frame, 1.0)
    out["cheer"] = made(1.0, still, cheer, rate=60)
    return out


def fade_in(frames, still, count=4):
    """The clip begins and ends in the same pose as the others."""
    for i, k in [(i, 1 - i / count) for i in range(count)] + [(len(frames) - 1 - i, 1 - i / count) for i in range(count)]:
        frame = frames[i]
        frame.turns = {n: slerp(q, still.turns[n], k) for n, q in frame.turns.items()}
        frame.shifts = {n: mix(frame.shifts.get(n, NONE), still.shifts.get(n, NONE), k) for n in {*frame.shifts, *still.shifts}}
        frame.at = mix(frame.at, still.at, k)


if __name__ == "__main__":
    drone = Figure(sys.argv[1], BONES, SCALE, level=("Head", "Eye", "Gun"))
    shape(drone)
    write(drone, "drone", COLORS, clips(drone), sys.argv[2], error=1.5)
