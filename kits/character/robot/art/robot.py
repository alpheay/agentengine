"""Makes the robot out of "RobotExpressive" (CC0) for the tool `tidy`.

    python3 robot.py RobotExpressive.glb OUT_FOLDER

New are smooth edges, eyes with light in them, an antenna, a lamp in the chest, bones for its face, feet that stand while
it walks, and the clips that the artist does not have: turns, backwards, blows from both sides, sitting, sleeping,
talking, looking around, pushing a button, and the faces.
"""
import sys

from figure import *  # noqa: F403

COLORS = {
    "paint": dict(color="#f0a22e", rough=0.42),
    "metal": dict(color="#8d97a6", rough=0.42, metal=0.35),
    "dark": dict(color="#1c2027", rough=0.22),
    "glow": dict(color="#49dcff", rough=0.5, light=1.7),
}
SIDES = ("l", "r")
LEGS = {f"leg.{s}": (f"thigh.{s}", f"shin.{s}", f"foot.{s}") for s in SIDES}
EYE = {"l": (-0.71, 3.58, -0.93), "r": (0.71, 3.58, -0.93)}
WALK, RUN = 1.6, 2.9


def ahead(side):
    """Where an eye looks: a little to its side."""
    return unit((-0.24 if side == "l" else 0.24, 0.02, -1.0))


def bones():
    out = [("hips", "Body", None), ("waist", "Hips", "hips"), ("spine", "Abdomen", "waist"), ("chest", "Torso", "spine"),
           ("neck", "Neck", "chest"), ("head", "Head", "neck"), ("antenna", (0.0, 4.36, 0.06), "head")]
    for s in SIDES:
        S, x = s.upper(), -1 if s == "l" else 1
        out += [(f"brow.{s}", (0.66 * x, 4.10, -1.0), "head"),
                (f"pupil.{s}", add(EYE[s], by(ahead(s), 0.385)), "head"),
                (f"shoulder.{s}", f"Shoulder.{S}", "chest"), (f"upper_arm.{s}", f"UpperArm.{S}", f"shoulder.{s}"),
                (f"forearm.{s}", f"LowerArm.{S}", f"upper_arm.{s}"),
                (f"hand.{s}", f"Palm2.{S} Palm1.{S} Palm3.{S}", f"forearm.{s}"),
                (f"thumb.{s}", f"Thumb.{S}", f"hand.{s}"), (f"thumb2.{s}", f"Thumb2.{S}", f"thumb.{s}")]
        for finger, old in (("index", "Index"), ("middle", "Middle"), ("ring", "Ring")):
            first = f"{old}1.{S}" if old != "Index" else f"Index.{S}"
            out += [(f"{finger}.{s}", first, f"hand.{s}"), (f"{finger}2.{s}", f"{old}2.{S}", f"{finger}.{s}")]
    for s in SIDES:
        S = s.upper()
        out += [(f"thigh.{s}", f"UpperLeg.{S}", "hips"), (f"shin.{s}", f"LowerLeg.{S}", f"thigh.{s}"),
                (f"foot.{s}", f"Foot.{S}", f"shin.{s}"), (f"toe.{s}", (-0.62 if s == "l" else 0.64, 0.025, -0.48), f"foot.{s}")]
    return out


def shape(robot):
    for material, mesh, piece in robot.parts():
        low, high = box(piece)
        if material == "Black":
            if len(piece) > 20:
                continue  # Its eyes are new.
            side = "l" if middle(piece)[0] < 0 else "r"
            robot.add("dark", [tuple((p, {f"brow.{side}": 1.0}) for p, _ in tri) for tri in piece], crease=20)
            continue
        rivet = len(piece) == 16
        robot.add("metal" if material == "Grey" or rivet else "paint", piece, crease=48)
    for s in SIDES:
        at, way = EYE[s], ahead(s)
        robot.solid("dark", "head", at, way, Y, dome(0.385, begin=-35, rows=8), parts=20)
        robot.solid("metal", "head", add(at, by(way, -0.06)), way, Y, ring(0.35, 0.46, -0.2, 0.13), parts=20)
        # The light in the eye is a flat drop that slides on the ball.
        robot.solid("glow", f"pupil.{s}", add(robot.rest[f"pupil.{s}"], by(way, -0.045)), way, Y,
                    dome(0.165, 0.42, rows=4, tall=1.35), parts=16)
    top = robot.rest["antenna"]
    robot.solid("metal", "antenna", top, Y, Z, [(0.17, -0.03, 1, 0.3), (0.13, 0.07, 0.6, 0.8), (0.045, 0.11, 0.7, 0.7),
                                                (0.036, 0.5, 1, 0)], parts=10)
    robot.solid("glow", "antenna", add(top, (0.0, 0.57, 0.0)), Y, Z, dome(0.105, begin=-80, rows=7), parts=12)
    # A lamp in the chest, in a ring.
    front, way = (0.0, 2.12, -0.545), unit((0.0, 0.10, -1.0))
    robot.solid("metal", "chest", front, way, Y, ring(0.13, 0.205, -0.08, 0.055), parts=18)
    robot.solid("glow", "chest", add(front, by(way, -0.02)), way, Y, dome(0.135, 0.3, rows=3), parts=18)
    robot.shade(("paint", "metal"), reach=0.55)
    # Whatever fits the hands of the other figures of the kits fits these too.
    for s in SIDES:
        hand, finger, thumb = (robot.rest[f"{n}.{s}"] for n in ("hand", "middle2", "thumb"))
        along = unit(sub(finger, hand))
        up = sub(thumb, hand)
        up = unit(sub(up, by(along, dot(up, along))))
        x = along if s == "r" else by(along, -1)
        z = cross(x, up)
        robot.slots[f"handslot.{s}"] = (f"hand.{s}", add(finger, by(z, -0.16)), quat_of(tuple(zip(x, up, z))))


# Movement ----------------------------------------------------------------------------------------------------------

def blink(frame, open_, wide=None):
    """How far the eyes are open: 1 is as usual, and 0 is off."""
    for s in SIDES:
        frame.sizes[f"pupil.{s}"] = (wide or (1.0 + 0.25 * (1 - open_) if open_ < 1 else open_), max(0.02, open_), 1.0)


def gaze(frame, x, y):
    """Where it looks without the head, up to 1 to each side."""
    for s in SIDES:
        frame.shifts[f"pupil.{s}"] = (0.10 * x, 0.09 * y, 0.02 * (abs(x) + abs(y)))


def brows(robot, frame, tilt, up):
    """`tilt` above 0 is angry, in degrees."""
    for s in SIDES:
        robot.bend(frame, f"brow.{s}", about(Z, tilt if s == "r" else -tilt))
        frame.shifts[f"brow.{s}"] = (0.0, up, 0.0)


def swing(robot, frames, step, loops=False, much=1.0):
    """The antenna is a spring on the head."""
    lean, speed = [0.0, 0.0], [0.0, 0.0]
    count = len(frames) - 1
    tips = [robot.solve(f)[1]["head"] for f in frames]
    ways = [add(tip, turn(f.turns["head"], (0.0, 1.9, 0.0))) for tip, f in zip(tips, frames)]
    for turn_ in range(3 if loops else 1):
        for i, frame in enumerate(frames):
            a, b, c = (ways[(i + k) % count] if loops else ways[min(count, max(0, i + k))] for k in (-1, 0, 1))
            pull = by(sub(add(a, c), by(b, 2)), 1 / step ** 2)
            pull = turn(back(frame.turns["head"]), pull)
            for k, along in enumerate((pull[0], pull[2])):
                for _ in range(4):
                    h = step / 4
                    speed[k] += h * (-420.0 * lean[k] - 7.0 * speed[k] - 2.4 * much * max(-60.0, min(60.0, along)))
                    lean[k] += h * speed[k]
                lean[k] = max(-0.7, min(0.7, lean[k]))
            if turn_ == (2 if loops else 0):
                frame.turns["antenna"] = normal(mul(frame.turns["head"], mul(about(Z, -math.degrees(lean[0])), about(X, math.degrees(lean[1])))))
    if loops:
        frames[-1] = frames[0].copy()


def arm(robot, frame, side, upper, lower=None, part=1.0):
    """Let an arm point somewhere: the upper part and the lower one. `side` 1 to its right for both arms alike."""
    x = -1 if side == "l" else 1
    for bone, way in ((f"upper_arm.{side}", upper), (f"forearm.{side}", lower or upper)):
        first = {"upper_arm": f"forearm.{side}", "forearm": f"hand.{side}"}[bone[:-2]]
        now = unit(turn(frame.turns[bone], robot.offset(first)))
        goal = unit((way[0] * x, way[1], way[2]))
        robot.bend(frame, bone, slerp(ONE, between(now, goal), part))


def fist(robot, frame, side, much=1.0):
    """Close the fingers."""
    along = unit(turn(frame.turns[f"hand.{side}"], robot.offset(f"middle.{side}")))
    axis = unit(cross(along, turn(frame.turns[f"hand.{side}"], sub(robot.offset(f"thumb.{side}"), robot.offset(f"middle.{side}")))))
    for finger in ("index", "middle", "ring"):
        robot.bend(frame, f"{finger}.{side}", about(axis, 45 * much))
        robot.bend(frame, f"{finger}2.{side}", about(axis, 50 * much))


def clips(robot):
    out = {}
    own = lambda name, *rest: robot.frames(name, *rest)
    idle, step = own("Idle")
    for i, frame in enumerate(idle):
        t = i * step
        shut = max(math.exp(-((t - at) / 0.055) ** 2) for at in (1.1, 2.75))
        blink(frame, 1 - 0.95 * shut)
        gaze(frame, keys([(0, 0), (0.6, 0), (0.75, 0.6), (1.6, 0.6), (1.75, 0), (3.33, 0)], t), 0)
    idle[-1] = idle[0].copy()
    swing(robot, idle, step, True)
    out["idle"] = Clip(idle, step, True)
    still = idle[0]

    walk, step = own("Walking")
    downs = robot.stand(walk, step, WALK / robot.scale, travel=1.75)
    swing(robot, walk, step, True)
    out["walk"] = Clip(walk, step, True, {"footstep": downs})
    whole = (len(walk) - 1) * step
    out["walk_back"] = Clip([f.copy() for f in reversed(walk)], step, True,
                            {"footstep": [(whole - t - 1.75 * robot.scale / WALK) % whole for t in downs]})
    run, step = own("Running")
    downs = robot.stand(run, step, RUN / robot.scale, travel=1.3, lift=0.35)
    swing(robot, run, step, True, 0.7)
    out["run"] = Clip(run, step, True, {"footstep": downs})

    def turning(way):
        length_, duty, rate = 0.8, 0.62, 120.0

        def change(frame, t):
            for k, (leg, rest) in enumerate((leg, robot.ground(leg)) for leg in robot.legs):
                p = (t / length_ - 0.5 * k) % 1.0
                half = rate * duty * length_ / 2
                if p <= duty:
                    angle, up = -half + rate * p * length_, 0.0
                else:
                    s = (p - duty) / (1 - duty)
                    angle, up = half - 2 * half * smooth(0, 1, s), 0.32 * math.sin(math.pi * s)
                q = about(Y, way * angle)
                frame.feet[leg] = (add(turn(q, rest), (0.0, up, 0.0)), q)
            frame.at = add(frame.at, (0.05 * wave(t / length_ - 0.3), -0.09 + 0.05 * wave(2 * t / length_), 0.0))
            robot.bend(frame, "head", about(Y, -way * 14))
            robot.bend(frame, "spine", about(Z, 2.5 * wave(t / length_)))
            gaze(frame, way * 0.9, 0)
        clip = made(length_, still, change, True, 30, {"footstep": [0.62 * length_ * 0 + 0.001, 0.5 * length_]})
        swing(robot, clip.frames, clip.step, True)
        return clip
    out["turn_left"], out["turn_right"] = turning(-1), turning(1)

    # In the air the game moves the body, so the clip does not. ----------------------------------------------------
    jump, step = own("Jump")
    def level(frame):
        robot.lift(frame, still.at[1] + 0.10 - frame.at[1])
        low = min(at[1] + turn(q, sub(p, robot.ground(leg)))[1] for leg, (at, q) in frame.feet.items()
                  for p in robot.sole(robot.legs[leg][-1]))
        robot.lift(frame, max(0.0, -low))
        return frame
    up = [level(f) for f in jump[4:12]]
    swing(robot, up, step)
    out["jump"] = Clip(up, step)
    high = up[-1]

    def flail(frame, t):
        for k, s in enumerate(SIDES):
            robot.bend(frame, f"upper_arm.{s}", mul(about(X, 14 * wave(t / 0.5 + 0.5 * k)), about(Z, 10 * wave(t / 0.5 + 0.25 + 0.5 * k))))
            at, turned = frame.feet[f"leg.{s}"]
            frame.feet[f"leg.{s}"] = (add(at, (0.0, 0.10 + 0.10 * wave(t / 0.5 + 0.5 * k), 0.20 * wave(t / 0.5 + 0.25 + 0.5 * k))),
                                      mul(about(X, 12 * wave(t / 0.5 + 0.5 * k)), turned))
        robot.bend(frame, "head", about(X, 5 * wave(t / 0.5)))
        brows(robot, frame, -8, 0.10)
    out["fall"] = made(0.5, high, flail, True)
    down_ = min(robot.lowest(f) for f in out["fall"].frames)
    for f in out["fall"].frames:
        robot.lift(f, max(0.0, -down_))
    swing(robot, out["fall"].frames, out["fall"].step, True, 2.0)
    land = [f.copy() for f in jump[14:]]
    for f in land:
        for leg in robot.legs:
            at, turned = f.feet[leg]
            f.feet[leg] = ((robot.ground(leg)[0], robot.ground(leg)[1], robot.ground(leg)[2]), slerp(turned, ONE, 0.8))
        f.at = (f.at[0], min(f.at[1], still.at[1]), f.at[2])
    fade(land, still, 5)
    swing(robot, land, step)
    out["land"] = Clip(land, step)

    # Blows ---------------------------------------------------------------------------------------------------------
    punch, step = own("Punch")
    swing(robot, punch, step)
    out["strike"] = Clip(punch, step)
    out["strike_2"] = made(0.7, still, lambda f, t: other_punch(robot, f, t))
    out["heavy"] = made(1.05, still, lambda f, t: hammer(robot, f, t))
    for name in ("strike_2", "heavy"):
        swing(robot, out[name].frames, out[name].step)

    def hurt(frame, t, much=1.0):
        k = keys([(0, 0), (0.07, 1), (0.16, 0.75), (0.4 * much ** 0.5, 0)], t) * much
        robot.bend(frame, "spine", about(X, 16 * k))
        # The head is loose, and comes back like a spring.
        spring = math.exp(-5 * t) * math.sin(2 * math.pi * 3.2 * t) * much * (1 - smooth(0.35 * much ** 0.5, 0.45 * much ** 0.5 + 0.1, t))
        robot.bend(frame, "head", mul(about(Z, 16 * spring), about(X, 26 * spring)))
        frame.shifts["head"] = (0.0, 0.22 * abs(spring), 0.0)
        frame.at = add(frame.at, (0.0, -0.12 * k, 0.16 * k))
        for s, x in (("l", -1), ("r", 1)):
            robot.bend(frame, f"upper_arm.{s}", mul(about(Z, 32 * k * x), about(X, 25 * k)))
        blink(frame, 1 - 0.85 * smooth(0, 0.05, t) * (1 - smooth(0.25 * much, 0.35 * much, t)))
        brows(robot, frame, -14 * min(1, k), 0.08 * min(1, k))
    out["hurt"] = made(0.5, still, hurt)

    def hurt_hard(frame, t):
        hurt(frame, t, 1.9)
        # A step back to keep its balance.
        for leg, a, b in (("leg.r", 0.04, 0.24), ("leg.l", 0.22, 0.42)):
            rest = frame.feet[leg][0]
            s = smooth(a, b, t) * (1 - smooth(0.52, 0.8, t)) if leg == "leg.r" else 0.0
            lift = 0.25 * (math.sin(math.pi * smooth(a, b, t)) + math.sin(math.pi * smooth(0.52, 0.8, t))) if leg == "leg.r" else 0.0
            frame.feet[leg] = (add(rest, (0.05 * s, lift, 0.75 * s)), about(X, -18 * (lift > 0) * math.sin(math.pi * smooth(a, b, t))))
        frame.at = add(frame.at, (0.0, 0.0, 0.18 * smooth(0.04, 0.24, t) * (1 - smooth(0.52, 0.8, t))))
    out["hurt_hard"] = made(0.9, still, hurt_hard)
    for name in ("hurt", "hurt_hard"):
        swing(robot, out[name].frames, out[name].step, much=1.4)

    die, step = own("Death")
    die += [die[-1].copy() for _ in range(18)]
    for i, frame in enumerate(die):
        t = i * step
        on = keys([(0, 1), (0.05, 0.3), (0.3, 0.5), (0.8, 0.5), (0.9, 0.1), (0.95, 0.7), (1.05, 0.05), (1.15, 0.45), (1.3, 0.0)], t)
        blink(frame, on, wide=0.4 + 0.75 * on if t > 0.8 else 1.1)
        if on < 0.02:
            for s in SIDES:
                frame.sizes[f"pupil.{s}"] = (0.02, 0.02, 0.02)
                frame.shifts[f"pupil.{s}"] = by(ahead(s), -0.25)
        brows(robot, frame, -16 * smooth(0, 0.2, t), 0.05)
    arms_up(robot, die)
    swing(robot, die, step, much=0.6)
    robot.lay(die)
    out["die"] = Clip(die, step)

    # Talk ----------------------------------------------------------------------------------------------------------
    for new, old, face in (("wave", "Wave", 1), ("cheer", "ThumbsUp", 1), ("yes", "Yes", 1), ("no", "No", -1)):
        frames, step = own(old)
        for i, frame in enumerate(frames):
            t = i / (len(frames) - 1)
            k = smooth(0.03, 0.2, t) * (1 - smooth(0.85, 0.98, t))
            brows(robot, frame, -6 * k if face > 0 else 12 * k, 0.05 * k if face > 0 else -0.03 * k)
            shut = math.exp(-((t - 0.45) / 0.03) ** 2)
            blink(frame, (1 + 0.12 * k * (face > 0)) * (1 - 0.95 * shut))
        swing(robot, frames, step)
        out[new] = Clip(frames, step)
    dance, step = own("Dance")
    for i, frame in enumerate(dance):
        k = i / (len(dance) - 1)
        brows(robot, frame, -5, 0.10 + 0.05 * wave(8 * k))
        blink(frame, 0.75 + 0.25 * wave(4 * k), wide=1.15)
    swing(robot, dance, step, True, 0.8)
    out["dance"] = Clip(dance, step, True)

    def talk(frame, t):
        a, b = wave(t / 1.2), wave(t / 0.6 + 0.2)
        robot.bend(frame, "head", mul(about(X, 5 * b), mul(about(Z, 5 * a), about(Y, 8 * wave(t / 2.4)))))
        k = 0.5 + 0.5 * wave(t / 2.4 - 0.25)
        arm(robot, frame, "r", (0.55, -0.7, -0.3), (0.25, 0.25 + 0.3 * b, -1.0), 0.75 * k)
        arm(robot, frame, "l", (0.55, -0.7, -0.3), (0.35, 0.15 - 0.3 * b, -1.0), 0.75 * (1 - k))
        brows(robot, frame, 0, 0.08 + 0.07 * a)
        blink(frame, 1 - 0.95 * math.exp(-((t - 1.5) / 0.055) ** 2))
    out["talk"] = made(2.4, still, talk, True)

    def look(frame, t):
        yaw = keys([(0, 0), (0.35, 48), (1.05, 48), (1.45, -48), (2.2, -48), (2.55, 0)], t)
        robot.bend(frame, "head", mul(about(Y, yaw), about(X, keys([(0, 0), (0.3, -6), (0.9, 8), (1.4, -4), (2.1, 6), (2.6, 0)], t))))
        robot.bend(frame, "spine", about(Y, 0.25 * yaw))
        gaze(frame, keys([(0, 0), (0.1, -1), (0.35, 0), (1.05, 0), (1.15, 1), (1.45, 0), (2.2, 0), (2.3, -1), (2.55, 0)], t), 0)
        brows(robot, frame, 0, keys([(0, 0), (0.4, 0.14), (1.0, 0.14), (1.2, 0), (1.5, 0.14), (2.2, 0.1), (2.6, 0)], t))
        blink(frame, 1 - 0.95 * max(math.exp(-((t - at) / 0.055) ** 2) for at in (0.2, 1.25)))
    out["look"] = made(2.7, still, look)

    def push(frame, t):
        k = keys([(0, 0), (0.35, 0.8), (0.45, 0.72), (0.55, 1.0), (0.7, 1.0), (1.1, 0)], t)
        arm(robot, frame, "r", (0.15, -0.25, -1.0), (-0.05, 0.12, -1.0), k)
        fist(robot, frame, "r", 0.8 * k)
        robot.bend(frame, "spine", mul(about(X, -9 * k), about(Y, 14 * k)))
        robot.bend(frame, "head", mul(about(X, -4 * k), about(Y, -14 * k)))
    out["interact"] = made(1.1, still, push)

    # Down ----------------------------------------------------------------------------------------------------------
    def down(frame, k):
        """Sits on the ground with its legs ahead."""
        frame.at = (0.0, still.at[1] + (0.62 - still.at[1]) * k, still.at[2] + 0.35 * k)
        for s, x in (("l", -1), ("r", 1)):
            rest = robot.ground(f"leg.{s}")
            goal = (0.72 * x, 0.42, -0.72)
            frame.feet[f"leg.{s}"] = (mix(rest, goal, smooth(0.15, 1.0, k)), about(X, 62 * smooth(0.3, 1.0, k)))
        robot.bend(frame, "spine", about(X, -16 * math.sin(math.pi * k) + 4 * k))

    def rest_arms(frame, k):
        for s in SIDES:
            arm(robot, frame, s, (0.75, -0.65, -0.05), (0.35, -0.55, -0.85), 0.85 * k)
    def sit(frame, t):
        k = smooth(0, 1, t / 0.7)
        down(frame, k)
        rest_arms(frame, k)
        robot.bend(frame, "head", about(X, 10 * math.sin(math.pi * k)))
    out["sit"] = made(0.7, still, sit)
    seat = out["sit"].frames[-1]

    def sitting(frame, t):
        k = t / 3.6
        robot.bend(frame, "spine", about(X, 1.2 * wave(k * 2)))
        robot.bend(frame, "head", mul(about(X, 2 * wave(k * 2 - 0.1)), mul(about(Y, 9 * wave(k)), about(Z, 6 * wave(k + 0.2)))))
        for x, s in ((-1, "l"), (1, "r")):
            at, turned = frame.feet[f"leg.{s}"]
            frame.feet[f"leg.{s}"] = (at, mul(about(X, 9 * wave(2 * k + (0.5 if x > 0 else 0))), turned))
        blink(frame, 1 - 0.95 * max(math.exp(-((t - at) / 0.055) ** 2) for at in (0.9, 2.6)))
    out["sitting"] = made(3.6, seat, sitting, True)

    def sleep(frame, t):
        k = smooth(0, 1, t / 0.7)
        down(frame, k)
        rest_arms(frame, k)
        off = smooth(0.6, 1.3, t)
        robot.bend(frame, "spine", about(X, -8 * off))
        robot.bend(frame, "head", mul(about(X, -24 * off), about(Z, 9 * off)))
        frame.shifts["head"] = (0.0, -0.10 * off, 0.0)
        on = keys([(0, 1), (0.6, 0.8), (0.95, 0.35), (1.05, 0.5), (1.3, 0.05)], t)
        blink(frame, on, wide=1.0 if on > 0.06 else 0.9)
        brows(robot, frame, -10 * off, -0.10 * off)
    out["sleep"] = made(1.5, still, sleep)
    asleep = out["sleep"].frames[-1]

    def sleeping(frame, t):
        k = t / 3.6
        robot.bend(frame, "spine", about(X, 1.6 * wave(k)))
        robot.bend(frame, "head", about(X, 1.6 * wave(k - 0.1)))
        # A light in the dark eyes, once a breath.
        blink(frame, 0.05 + 0.10 * max(0, wave(k)), wide=0.9)
    out["sleeping"] = made(3.6, asleep, sleeping, True)
    out["rise"] = made(0.8, still, lambda f, t: sit(f, 0.7 * (1 - t / 0.8)))
    for name in ("talk", "sitting", "sleeping", "turn_left", "turn_right"):
        swing(robot, out[name].frames, out[name].step, True)
    for name in ("look", "sit", "sleep", "rise", "interact"):
        swing(robot, out[name].frames, out[name].step)

    # Faces, for a layer on top of the rest: from the usual one to another in a moment. ----------------------------
    faces = {"happy": (-8, 0.11, (1.18, 0.72), (0, 0.35)), "angry": (23, -0.13, (1.15, 0.62), (0, -0.1)),
             "sad": (-24, 0.03, (0.85, 0.85), (0, -0.8)), "surprised": (-4, 0.20, (1.42, 1.32), (0, 0)),
             "bored": (0, -0.17, (1.12, 0.40), (0.35, 0.1))}
    bare = robot.still()
    for face, (tilt, up_, size, eyes) in faces.items():
        def change(frame, t):
            k = keys([(0, 0), (0.09, 1.12), (0.16, 1.0)], t)
            brows(robot, frame, tilt * k, up_ * k)
            for s in SIDES:
                frame.sizes[f"pupil.{s}"] = (1 + (size[0] - 1) * k, 1 + (size[1] - 1) * k, 1.0)
            gaze(frame, eyes[0] * k, eyes[1] * k)
        out[face] = made(1 / 6, bare, change, rate=30)
    out["calm"] = made(1 / 6, bare, lambda f, t: None)
    return out


def fade(frames, goal, count):
    """The last frames go over into another pose."""
    for i in range(count):
        frame = frames[len(frames) - count + i]
        k = smooth(0, 1, (i + 1) / count)
        frame.turns = {n: slerp(q, goal.turns[n], k) for n, q in frame.turns.items()}
        frame.shifts = {n: mix(frame.shifts.get(n, NONE), goal.shifts.get(n, NONE), k) for n in {*frame.shifts, *goal.shifts}}
        frame.at = mix(frame.at, goal.at, k)
        frame.feet = {leg: (mix(at, goal.feet[leg][0], k), slerp(q, goal.feet[leg][1], k)) for leg, (at, q) in frame.feet.items()}


def arms_up(robot, frames):
    """The arms of the one who fell lie beside it, and not in the ground."""
    for s in SIDES:
        own = [n for n in robot.below(f"forearm.{s}")]
        need = []
        for frame in frames:
            best = None
            for axis in (X, Y, Z):
                for sign in (-1, 1):
                    for angle in range(0, 91, 3):
                        test = frame.copy()
                        robot.bend(test, f"upper_arm.{s}", about(axis, sign * angle))
                        if robot.lowest(test, own) > 0.0:
                            if best is None or angle < best[0]:
                                best = (angle, axis, sign)
                            break
            need.append(best or (0, X, 1))
        last = need[-1]
        most = 0.0
        for i, frame in enumerate(frames):
            angle = need[i][0] if need[i][1:] == last[1:] else 0.0 if need[i][0] == 0 else last[0]
            most = max(most * 0.0, angle) if i < len(frames) - 1 else last[0]
            robot.bend(frame, f"upper_arm.{s}", about(last[1], last[2] * most))


def other_punch(robot, frame, t):
    """With the left, from below."""
    back_, hit = keys([(0, 0), (0.14, 1), (0.24, 0)], t), keys([(0, 0), (0.14, 0), (0.24, 1), (0.36, 1), (0.7, 0)], t)
    twist = 24 * back_ - 34 * hit
    robot.bend(frame, "spine", mul(about(Y, twist), about(X, -7 * hit)))
    robot.bend(frame, "head", about(Y, -0.85 * twist))
    arm(robot, frame, "l", (0.55, -0.75, 0.55), (0.25, -0.5, -0.7), back_)
    arm(robot, frame, "l", (0.0, 0.05, -1.0), (-0.22, 0.42, -1.0), hit)
    arm(robot, frame, "r", (0.45, -0.75, 0.35), (0.1, 0.1, -1.0), 0.7 * hit)
    fist(robot, frame, "l", max(back_, hit))
    fist(robot, frame, "r", 0.8 * hit)
    step = smooth(0.1, 0.24, t) * (1 - smooth(0.42, 0.66, t))
    lift = 0.16 * (math.sin(math.pi * smooth(0.1, 0.24, t)) + math.sin(math.pi * smooth(0.42, 0.66, t)))
    at, turned = frame.feet["leg.l"]
    frame.feet["leg.l"] = (add(at, (0.0, lift, -0.55 * step)), turned)
    frame.at = add(frame.at, (0.0, -0.10 * step, -0.28 * step))
    brows(robot, frame, 20 * max(back_, hit), -0.08 * max(back_, hit))


def hammer(robot, frame, t):
    """Both arms up, and down on whatever is there."""
    up = keys([(0, 0), (0.36, 1), (0.44, 1), (0.54, 0)], t)
    hit = keys([(0, 0), (0.44, 0), (0.54, 1), (0.74, 1), (1.05, 0)], t)
    robot.bend(frame, "spine", about(X, 20 * up - 34 * hit))
    robot.bend(frame, "head", about(X, -6 * up + 22 * hit))
    for s in SIDES:
        arm(robot, frame, s, (0.35, 1.0, 0.10), (-0.10, 1.0, 0.35), up)
        arm(robot, frame, s, (0.18, -0.35, -1.0), (-0.08, -0.80, -1.0), hit)
        fist(robot, frame, s, max(up, hit))
    frame.at = add(frame.at, (0.0, 0.03 * up - 0.34 * hit, -0.12 * hit))
    brows(robot, frame, 22 * max(up, hit), -0.10 * max(up, hit))


if __name__ == "__main__":
    robot = Figure(sys.argv[1], bones(), 0.4, LEGS, level=("Neck", "Head"))
    shape(robot)
    write(robot, "robot", COLORS, clips(robot), sys.argv[2], error=1.5)
