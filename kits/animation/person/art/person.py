"""Makes the clips of persons from those of two packs, and some of its own. Needs numpy.

python3 person.py KAYKIT QUATERNIUS OUT.glb, then `tidy person.toml` turns, scales and compresses what it writes.
KAYKIT has the files Rig_Medium_*.glb of KayKit Character Animations 1.1. QUATERNIUS has ual1_clips.glb and
ual2_clips.glb, the clips of both Universal Animation Libraries. Neither is kept here: kit.toml says where they are."""
import sys
from pathlib import Path
from retarget import *

KAY, QUA, OUT = sys.argv[1:4]
kay = Rig(f"{KAY}/Rig_Medium_General.glb")
for part in ("MovementBasic", "MovementAdvanced", "CombatMelee", "CombatRanged", "Simulation", "Tools", "Special"):
    kay.add(f"{KAY}/Rig_Medium_{part}.glb")
one, two = ual(f"{QUA}/ual1_clips.glb"), ual(f"{QUA}/ual2_clips.glb")
clips = {}
SIZE = 0.8                                      # What `tidy` makes of these units: metres.
LEFT_ARM, RIGHT_ARM = (["upperarm." + s, "lowerarm." + s, "wrist." + s, "hand." + s, "handslot." + s] for s in "lr")
LEFT_LEG, RIGHT_LEG = (["upperleg." + s, "lowerleg." + s, "foot." + s, "toes." + s] for s in "lr")
IDLE = kay.clip("Idle_A")
UP, FRONT, LEFT = np.array([0, 1.0, 0]), np.array([0, 0, 1.0]), np.array([1.0, 0, 0])


# --- What is wrong with a clip that was made for somebody else

def level(clip, keep=0.4, down=7):
    """These heads are large: what is a nod for others hides the face. Keeps a part of how far it looks down."""
    out = clip.world()
    front = turn(out.heading("head"), FRONT)
    pitch = np.degrees(np.arcsin(np.clip(-front[:, 1], -1, 1))) - down
    change = -(1 - keep) * pitch * np.exp(-(pitch / 65) ** 4) - down
    side = unit(np.cross(UP, front) + 1e-9)
    out.swing("head", about(side, change))
    return out.clip()


def facing(clip, most=50):
    """Who turns the whole body for a blow still looks at whom it is for: at most so many degrees to the side."""
    out = clip.world()
    front = turn(out.heading("head"), FRONT)
    side = np.degrees(np.unwrap(np.arctan2(front[:, 0], front[:, 2])))
    out.swing("head", about(UP, most * np.tanh(side / most) - side))
    return out.clip()


BALLS = (("head", (0, 0.42, 0), 0.40), ("head", (0, 0.6, 0), 0.36), ("hand.l", (0, 0.05, 0), 0.09),
         ("hand.r", (0, 0.05, 0), 0.09))
ROUND = BALLS + (("chest", (0, 0, 0), 0.24), ("hips", (0, 0.05, 0), 0.24), ("foot.l", (0, 0, 0), 0.12),
                 ("foot.r", (0, 0, 0), 0.12))


def lowest(out, balls):
    """How far the lowest of some balls around bones is above the ground."""
    return np.min([(out.bone(bone) + turn(out.heading(bone), at))[:, 1] - size for bone, at, size in balls], 0)


def soft(values, width):
    weights = np.exp(-(np.arange(-width, width + 1) / (width / 2)) ** 2)
    return np.convolve(np.pad(values, width, "edge"), weights / weights.sum(), "valid")


def above(clip, width=5):
    """Lifts the body where a round head or a hand would be in the ground."""
    out = clip.world()
    need = np.maximum(-lowest(out, BALLS), 0)
    n = width // 2
    need = np.max([np.pad(need, n)[k:k + len(need)] for k in range(2 * n + 1)], 0)
    lift = np.maximum(soft(need, width), 0)
    out.move(np.stack([lift * 0, lift, lift * 0], 1))
    return out.clip()


def touching(clip, a, b, width=4):
    """From `a` to `b` seconds the lowest part of the body rolls over the ground."""
    out = clip.world()
    t = out.times
    part = smooth((t - a) / 0.08) * smooth((b - t) / 0.08)
    lift = soft(-lowest(out, ROUND) * part, width)
    out.move(np.stack([lift * 0, lift, lift * 0], 1))
    return out.clip()


def pillow(clip):
    """Who lies on the back rests on the back of a large head, with the body a little up."""
    out = clip.world()
    for _ in range(3):
        need = soft(np.maximum(-lowest(out, BALLS[:2]), 0), 4)
        way = out.bone("head") - out.bone("spine")
        side = unit(np.cross(way, UP))
        out.swing("spine", about(side, np.degrees(np.arcsin(np.clip(need / 0.95, 0, 0.5)))))
    return out.clip()


def knee(out, side, front):
    """Where a knee points, and to the front when the leg is almost straight: else it would jump from side to side."""
    hip, bend, foot = (out.bone(f"{bone}.{side}") for bone in ("upperleg", "lowerleg", "foot"))
    way = unit(foot - hip)
    return bend - hip - way * np.sum((bend - hip) * way, 1, keepdims=True) + np.asarray(front) * 0.1


def into(clip, hips=None, spine=None, chest=None, head=None):
    """More of a movement: moves the hips and bends the body by keys, while the feet stay where they are."""
    out = clip.world()
    feet = {s: (out.bone(f"foot.{s}").copy(), {i: out.w[:, i].copy() for i in out.below(f"foot.{s}")}) for s in "lr"}
    front = turn(out.heading("hips"), (0, 0, 1))
    knees = {s: knee(out, s, front) for s in "lr"}
    if hips:
        out.move(curve(hips, out.times))
    for bone, keys in (("spine", spine), ("chest", chest), ("head", head)):
        if keys:
            x, y, z = curve(keys, out.times).T
            out.swing(bone, euler(x, y, z))
    if hips:
        for s, (place, turned) in feet.items():
            out.limb((f"upperleg.{s}", f"lowerleg.{s}", f"foot.{s}"), place, knees[s])
            for i, value in turned.items():
                out.w[:, i] = value
        out.settle()
    return out.clip()


def always(x, y, z):
    return [(0, (x, y, z))]


def after(a, b, fade=0.1):
    """One clip after another, mixed for `fade` seconds."""
    n = round(fade * RATE)
    tail, head = a.turns[-n - 1:], b.turns[:n + 1]
    part = smooth(np.linspace(0, 1, n + 1))
    turns = np.concatenate([a.turns[:-n - 1], mix(tail, head, part[:, None]), b.turns[n + 1:]])
    between = a.places[-n - 1:] + (b.places[:n + 1] - a.places[-n - 1:]) * part[:, None, None]
    places = np.concatenate([a.places[:-n - 1], between, b.places[n + 1:]])
    return Clip(a.rig, turns, places, (len(turns) - 1) / RATE)


def at_height(clip, shoulders):
    """Moves the body so that the shoulders are at this height most of the time."""
    out = clip.world()
    by = shoulders - (out.bone("upperarm.l")[:, 1].mean() + out.bone("upperarm.r")[:, 1].mean()) / 2
    return out.move((0, by, 0)).clip()


# --- Walking to the side: the legs of a walk go there, chest and head go on looking ahead

def aside(clip, hips, chest=12, sign=1):
    """`hips`: degrees to the left by which they turn. The feet go exactly to the left, whatever the hips do."""
    out = clip.world()
    way = about(UP, np.full(len(out.w), 90.0 * sign))
    lower = [i for i in out.below("hips") if i not in out.below("spine")]
    root = out.rig.at["hips"]
    feet = {s: turn(way, out.bone(f"foot.{s}")) for s in "lr"}
    heading = {s: mul(about(UP, np.full(len(out.w), float(hips * sign))), out.heading(f"foot.{s}")) for s in "lr"}
    toes = {s: mul(back(out.heading(f"foot.{s}")), out.heading(f"toes.{s}")) for s in "lr"}
    turned = about(UP, np.full(len(out.w), float(hips * sign)))
    place = turn(way, out.p[:, root])
    out.places[:, root] = place - out.p[:, out.rig.parent[root]]
    for i in lower:
        out.w[:, i] = mul(turned, out.w[:, i])
    for bone, part in (("spine", 0.5), ("chest", 0.0)):
        i = out.rig.at[bone]
        out.w[:, i] = mul(about(UP, np.full(len(out.w), sign * (chest + (hips - chest) * part))), out.w[:, i])
    for i in out.below("chest")[1:]:
        out.w[:,
              i] = mul(about(UP, np.full(len(out.w), sign * float(chest if out.rig.names[i] != "head" else chest / 2))),
                       out.w[:, i])
    out.settle()
    for s in "lr":
        out.limb((f"upperleg.{s}", f"lowerleg.{s}", f"foot.{s}"), feet[s], turn(turned, (0, 0, 1)))
        out.w[:, out.rig.at[f"foot.{s}"]] = heading[s]
        out.w[:, out.rig.at[f"toes.{s}"]] = mul(heading[s], toes[s])
    return out.settle().clip()


def planted(clip, middle, was, front, behind, speed):
    """A run whose feet only brush the ground gets steps that stand: each foot stays in one place of the ground while
    the body goes from `front` to `behind` with this speed. `middle`: when the left and the right foot are below the
    body, `was`: for how long before and after that they were low."""
    out = clip.world()
    t, whole = out.times, clip.length
    half = (front + behind) / speed / 2
    for s, center in zip("lr", middle):
        x = (t - center + whole / 2) % whole - whole / 2
        stands = np.abs(x) <= half
        # In the air it takes its time to come forward below the body, where the old one is there in a moment.
        air = np.clip((np.abs(x) - half) / (whole / 2 - half), 0, 1)
        far = was + (air + 0.7 * np.sin(np.pi * air) / np.pi) * (whole / 2 - was)
        old = Clip(clip.rig, *clip.at((center + np.where(stands, x / half * was, np.sign(x) * far)) % whole),
                   whole).world()
        ends = Clip(clip.rig, *clip.at(np.array([center - was, center + was])), 1).world().bone(f"toes.{s}")
        toe = old.bone(f"toes.{s}")
        low = kay.world(kay.turns[None], kay.places[None])[1][0, kay.at[f"toes.{s}"], 1]
        # Behind the step and before it the foot finds its old way again.
        fade = 1 - smooth((np.abs(x) - half) / 0.12)
        goal = toe.copy()
        for end, z, side in ((ends[0], front, x < 0), (ends[1], -behind, x >= 0)):
            goal[side, 1] += (low - end[1]) * fade[side]
            goal[side, 2] += (z - end[2]) * fade[side]
        # Below the body the foot that comes forward is far from the ground.
        goal[:, 1] += 0.06 * (1 - smooth((whole / 2 - np.abs(x)) / 0.2))
        goal[stands, 1] = low
        goal[stands, 2] = front - (x[stands] + half) * speed
        out.limb((f"upperleg.{s}", f"lowerleg.{s}", f"foot.{s}"), old.bone(f"foot.{s}") + goal - toe,
                 knee(old, s, (0, 0, 1)))
        for bone in ("foot", "toes"):
            out.w[:, out.rig.at[f"{bone}.{s}"]] = old.heading(f"{bone}.{s}")
    return out.settle().clip()


# --- Clips by keys: a pose, and where hands, feet, hips and head are at certain moments

class Keys:
    def __init__(self, seconds, base=IDLE, at=0.0):
        n = round(seconds * RATE) + 1
        turns, places = base.at(np.full(n, at))
        self.out = Clip(kay, turns, places, seconds).world()
        self.t = self.out.times
        self.held = {}

    def body(self, hips=((0, (0, 0, 0)),), pelvis=((0, (0, 0, 0)),), spine=((0, (0, 0, 0)),), chest=((0, (0, 0, 0)),),
             head=((0, (0, 0, 0)),)):
        """`hips`: how far they are moved. The others: degrees down, to the left and to the right side (see `euler`)."""
        self.out.move(curve(hips, self.t))
        for bone, keys in (("hips", pelvis), ("spine", spine), ("chest", chest), ("head", head)):
            x, y, z = curve(keys, self.t).T
            self.out.swing(bone, euler(x, y, z))
        return self

    def limb(self, kind, side, keys, bend=None, heading=None, part=1.0):
        """Brings a wrist or an ankle to places, and turns the hand or foot by degrees from how it rests."""
        bones = ("upperarm", "lowerarm", "wrist") if kind == "hand" else ("upperleg", "lowerleg", "foot")
        self.out.limb(tuple(f"{bone}.{side}" for bone in bones), curve(keys, self.t), bend, part)
        if heading is not None:
            rest, _ = kay.world(kay.turns[None], kay.places[None])
            top = "wrist" if kind == "hand" else "foot"
            x, y, z = curve(heading, self.t).T
            turned = euler(x, y, z)
            for i in self.out.below(f"{top}.{side}"):
                self.out.w[:, i] = mul(turned, rest[0, i])
            self.out.settle()
        return self

    def clip(self):
        return self.out.clip()


exec((Path(__file__).parent / "clips.py").read_text())
write(OUT, kay, clips)
print(len(clips), "clips,", round(sum(clip.length for clip in clips.values()), 1), "seconds")
