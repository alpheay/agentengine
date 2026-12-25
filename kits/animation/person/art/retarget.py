"""Brings the clips of Quaternius' skeletons onto the medium skeleton of KayKit: shorter legs, a bigger head, no collar
bones.

The turns are copied in the space of the model. Then the hips are set to a height that fits the legs, and the feet are
brought to where they were, in steps as long as the shorter legs make them."""
from rig import *

UAL = {"hips": "pelvis", "spine": "spine_01", "chest": "spine_03", "head": "Head"}
for s in "lr":
    UAL |= {f"upperarm.{s}": f"upperarm_{s}", f"lowerarm.{s}": f"lowerarm_{s}", f"wrist.{s}": f"hand_{s}",
            f"hand.{s}": f"hand_{s}",
            f"upperleg.{s}": f"thigh_{s}", f"lowerleg.{s}": f"calf_{s}", f"foot.{s}": f"foot_{s}",
            f"toes.{s}": f"ball_{s}"}


class Source:
    """A skeleton that rests like a T, and what its bones are called here."""

    def __init__(self, rig, names):
        self.rig, self.names = rig, names
        w, p = rig.world(rig.turns[None], rig.places[None])
        self.w, self.p = w[0], p[0]


def ual(path):
    return Source(Rig(path), UAL)


def bring(source, name, to, step=None):
    """A clip of a source on the bones of `to`. `step`: how much of the length of its steps is kept."""
    clip = source.rig.clip(name)
    w, p = source.rig.world(clip.turns, clip.places)
    out = to.rest(len(w), clip.length).world()
    rest_w, rest_p = out.w.copy(), out.p.copy()

    def moved(bone):
        i = source.rig.at[source.names[bone]]
        return mul(w[:, i], back(source.w[i]))
    for bone in to.names:
        if bone in source.names:
            out.w[:, to.at[bone]] = mul(moved(bone), rest_w[:, to.at[bone]])
    for i, bone in enumerate(to.names):
        if bone.startswith("handslot"):
            hand = to.parent[i]
            out.w[:, i] = mul(mul(out.w[:, hand], back(rest_w[:, hand])), rest_w[:, i])
    at = {bone: source.rig.at[source.names[bone]] for bone in source.names}
    leg = {"l": (at["upperleg.l"], at["lowerleg.l"]), "r": (at["upperleg.r"], at["lowerleg.r"])}
    ankle_rest = {s: source.p[at[f"foot.{s}"]] for s in "lr"}
    ankle = {s: p[:, at[f"foot.{s}"]] for s in "lr"}
    hip_rest = (source.p[leg["l"][0]] + source.p[leg["r"][0]]) / 2
    hip = (p[:, leg["l"][0]] + p[:, leg["r"][0]]) / 2
    own_hip = (rest_p[0, to.at["upperleg.l"]] + rest_p[0, to.at["upperleg.r"]]) / 2
    own_ankle = rest_p[0, to.at["foot.l"]][1]
    size = (own_hip[1] - own_ankle) / (hip_rest[1] - (ankle_rest["l"][1] + ankle_rest["r"][1]) / 2)
    step = step or size
    low = (ankle_rest["l"][1] + ankle_rest["r"][1]) / 2

    def place(v):
        return np.stack([v[:, 0] * step, own_ankle + (v[:, 1] - low) * size, (v[:, 2] - hip_rest[2]) * step], 1)
    hips = to.at["hips"]
    above = own_hip - rest_p[0, hips]
    root = place(hip) - turn(mul(out.w[:, hips], back(rest_w[:, hips])), np.broadcast_to(above, hip.shape))
    out.places[:, hips] = root - rest_p[:, to.parent[hips]]
    out.settle()
    for s, sign in (("l", 1), ("r", -1)):
        foot = to.at[f"foot.{s}"]
        # A foot keeps its distance from the line between the hips, which are wider here.
        extra = turn(mul(out.w[:, hips], back(rest_w[:, hips])), np.array([1.0, 0, 0]))
        extra[:, 1] = 0
        aside = sign * (rest_p[0, foot][0] * sign - abs(ankle_rest[s][0]) * step)
        target = place(ankle[s]) + unit(extra) * aside
        knee_way = p[:, leg[s][1]] - (p[:, leg[s][0]] + ankle[s]) / 2
        front = turn(out.w[:, to.at[f"upperleg.{s}"]], turn(back(rest_w[0, to.at[f"upperleg.{s}"]]),
                                                            np.array([0, 0, 1.0])))
        out.limb((f"upperleg.{s}", f"lowerleg.{s}", f"foot.{s}"), target, knee_way + front * 0.05)
    return out.clip()
