"""Blades, fists, shields, armour, bodies and voices."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "steps", "art"))
from sounds import *

PIECE = "sound/combat"
FOLDER = "sounds/combat/"
GLOVE, MEDIUM, BIG = "Boxing Glove", "Swishes, Medium", "Swishes, Big"
SWORDS, SCRAPES = "Swords Fighting", "Hits, Scrapes"


def put(name, sounds, level, peak=-3.0, quality=0.4, drive=0):
    """`drive` makes a blow dense, so that it is loud without a sharp peak."""
    sounds = [squeeze(norm(x), drive) for x in sounds] if drive else sounds
    takes(PIECE, FOLDER + name, sounds, level, peak, quality)


def edge(dice, points, seconds, wide=0.35):
    """The high air at the edge of a blade."""
    x = moving(dice.noise(seconds), [(t * seconds, hz) for t, hz in points], wide)
    return norm(shape(x, [(0, 0), (seconds * 0.45, 1), (seconds * 0.6, 0.8), (seconds, 0)]))


# ---- Through the air

out = []
for i, (a, b, tones) in enumerate(((4.02, 4.36, 4), (6.12, 6.42, 3), (7.8, 8.1, 2), (8.98, 9.3, 3), (10.88, 11.22, 4), (2.6, 2.86, 2))):
    dice = Dice(10 + i)
    air = bit(MEDIUM, a, b, tones, 130, since=-26)
    long = max(0.2, min(0.26, len(air) / RATE))
    thin = edge(dice, [(0, dice.near(2300)), (0.45, dice.near(6200)), (1, dice.near(1900))], long)
    out.append(ends(mix(shelf(air, 2500, 4), (thin, -11, 0)), 0.004, 0.06))
put("swing", out, -17)

out = []
for i, (a, b, tones) in enumerate(((1.28, 1.64, 0), (3.74, 4.12, 1), (6.18, 6.56, -1), (8.63, 9.02, 2), (9.84, 10.22, 0))):
    dice = Dice(20 + i)
    air = bit(BIG, a, b, tones, 75, since=-26)
    long = min(0.36, len(air) / RATE)
    thin = edge(dice, [(0, dice.near(800)), (0.45, dice.near(2600)), (1, dice.near(600))], long, 0.5)
    out.append(ends(mix(shelf(air, 1800, 5), (thin, -8, 0)), 0.005, 0.08))
put("swing-heavy", out, -14)

out = [bit(MEDIUM, a, b, tones, 90, since=-26) for a, b, tones in ((9.76, 10.22, -1), (15.8, 16.3, 0), (17.44, 17.96, -2), (20.08, 20.6, 1))]
put("whoosh", [ends(shelf(x, 1500, 5), 0.006, 0.1) for x in out], -15)

# ---- On a body

gloves = [bit(GLOVE, a, a + 0.4, above=50, longest=0.2) for a in (0.13, 1.18, 27.95, 28.62, 35.9, 48.2, 23.64, 41.3, 33.35, 46.07)]
snaps = [bit(p, above=180) for p in ("Gore/slap", r"extra/baseball_hit\.wav", "baseball_hit_2")]
crunch = bit("crunch_quick", above=300)


def blow(dice, long, top=95, bottom=45):
    """What is felt more than heard."""
    t = seconds(long * 3)
    return norm(fall(sweep(t, [(0, dice.near(top)), (long, dice.near(bottom)), (long * 3, bottom)]), long) * np.minimum(1, t / 0.002))


out = []
for i in range(6):
    dice = Dice(30 + i)
    snap = pitch(snaps[i % 3], dice.between(-4, 1))
    out.append(ends(mix((gloves[i], 0), (snap, -5, 0.001), (pitch(crunch, dice.between(-3, 3)), -13, 0.004), (blow(dice, 0.05), -5)), last=0.05))
put("hit", out, -10, drive=3.2)

dull = [bit(p, above=35) for p in ("impact_heavy_dull.wav", "impact_heavy_dull_2", "harsh_thud", "chequered/Combat.*kick")]
out = []
for i in range(4):
    dice = Dice(40 + i)
    snap = pitch(snaps[(i + 1) % 3], dice.between(-6, -2))
    parts_of_it = (gloves[(i * 3 + 1) % 10], -2), (pitch(dull[i], -2), -1, 0.002), (snap, -6), (pitch(crunch, -4 + i), -9, 0.012)
    out.append(ends(mix(*parts_of_it, (blow(dice, 0.09, 85, 38), -1)), last=0.08))
put("hit-heavy", out, -8, -2, drive=2.2)

slice_ = bit("Weapons/sword_slice", 0.12, 0.6, above=900)
wet = [bit("splat_quick", above=90), bit("splat_double_quick", above=90), bit("impact_wet.wav", above=90), bit("impact_wet_big", 0.2, 0.6, above=90)]
out = []
for i in range(5):
    dice = Dice(50 + i)
    blade = pitch(slice_, (-3, 0, 2, -1, 3)[i])
    blade = blade if i % 2 else shelf(blade, 5000, -4)
    out.append(ends(mix((blade, -9), (pitch(wet[i % 4], dice.between(-3, 2)), -3, 0.012), (gloves[(i * 2 + 1) % 10], -3, 0.008)), last=0.05))
put("slash", out, -11)

stab = bit("cork_stabbed", 0.08, above=60)
put("stab", [ends(mix((pitch(stab, t), 0), (pitch(wet[i], -2 + i), -6, 0.01), (gloves[i + 4], -5)), last=0.05) for i, t in enumerate((-2, 0, 2))], -11.5, drive=2.2)

put("punch", [ends(mix((gloves[i], 0), (pitch(snaps[0], -5 + i), -9, 0.001)), last=0.05) for i in range(6)], -11, drive=3.2)
put("kick", [ends(mix((pitch(gloves[i + 6], -4), 0), (pitch(dull[3], i - 1), -7), (bit("Cloth_Coat", a, a + 0.5, above=150), -12)), last=0.05) for i, a in enumerate((2.5, 3.9, 12.9))], -10, drive=3)

# ---- Steel, wood and shields

# After 108 seconds nothing hums in this recording.
clashes = [(a, b) for a, b in parts(SWORDS, 0.03, -14) if a > 108.5]
found = []
for a, b in clashes:
    x = load(SWORDS, a, b + 0.12)
    if np.exp(nature(x)[0]) > 0.11:
        found.append(norm(trim(high(x, 140), -20, -44, 0.0015, 0.06, 0.42)))
found = alike(found, 6)


def steel(dice, low_, long, count=9):
    """A blade that rings. Its partials are those of a bar that also turns, and each is two that beat."""
    hz = [low_ * r for r in (1, 1.83, 2.76, 3.9, 5.4, 7.1, 8.93, 11.2, 13.3)][:count]
    found = []
    for k, h in enumerate(h for h in hz if h < 15000):
        volume, last = dice.near(0.85**k, 0.4), long / (1 + 0.35 * k)
        found += [(h, volume, last), (h * dice.between(1.002, 1.009), volume * 0.7, last * dice.between(0.5, 0.9))]
    return norm(rings(seconds(long * 4), found, dice))


out = []
for i, x in enumerate(found):
    dice = Dice(60 + i)
    body = bit("metal_blunt_tap", above=200, tones=dice.between(-5, 2))
    out.append(ends(mix((pitch(x, dice.between(-4, -1)), 0), (body, -9), (steel(dice, 610, 0.07), -15), (blow(dice, 0.03, 260, 150), -9)), last=0.08))
put("clash", [shelf(x, 6500, -3) for x in out], -10.5, drive=1.6)

clang = bit("Materials/metal_clang", above=150)
boards = [bit("Board Drop 01", above=80, longest=0.22), bit("Board Drop 04", above=80, longest=0.16), bit("baseball_bat_on_wood", above=80), bit("wood_small_hollow", above=80)]
out = []
for i in range(5):
    dice = Dice(70 + i)
    plate = fall(pitch(clang, (-9, -7, -11, -8, -10)[i]), 0.11, 0.02)
    hit = pitch(found[i], -3)
    out.append(ends(mix((plate, -5), (hit, -4), (pitch(boards[i % 4], -4), -4), (blow(dice, 0.05, 150, 80), -3)), last=0.07))
put("block", [shelf(x, 5000, -4) for x in out], -9)

out = []
for i in range(4):
    dice = Dice(80 + i)
    second = pitch(boards[(i + 2) % 4], dice.between(-8, -4))
    out.append(ends(mix((pitch(boards[i], dice.between(-5, -1)), 0), (second, -3, 0.002), (gloves[i], -4), (blow(dice, 0.05, 130, 75), -3)), last=0.06))
put("block-wood", out, -10, drive=2.2)

ping = bit("Weapons/sword_clash_2", above=500)
out = []
for i in range(3):
    dice = Dice(90 + i)
    ring = steel(dice, (940, 1060, 860)[i], 0.22)
    out.append(ends(mix((pitch(ping, (-2, 1, -4)[i]), -3), (found[i + 2], -3), (ring, -8, 0.002), (blow(dice, 0.03, 300, 170), -10)), last=0.25))
put("parry", out, -10)

shings = [norm(trim(high(load(SCRAPES, a, b + 0.15), 250), -28, -46, 0.004, 0.12)) for a, b in ((38.68, 39.1), (44.2, 44.7), (69.86, 70.5))]
leather = [bit("Cloth_Coat", a, a + 0.6, above=200) for a in (5.45, 8.5, 9.85)]
out = [ends(mix((leather[i], -14), (pitch(x, -2 + i), 0, 0.03), (steel(Dice(100 + i), 780 + 60 * i, 0.12), -22, 0.18)), last=0.15) for i, x in enumerate(shings)]
put("draw", out, -16)
back = [norm(trim(high(load(SCRAPES, a, b + 0.1), 250), -28, -46, 0.004, 0.06)) for a, b in ((50.92, 51.4), (52.46, 52.95), (63.66, 64.2))]
tap = bit("metal_blunt_tap", above=160, tones=-3)
out = [ends(mix((pitch(x, -3), -2), (fall(pitch(tap, i * 2), 0.05), -4, len(x) / RATE * 0.8), (leather[i], -12, 0.05)), last=0.08) for i, x in enumerate(back)]
put("sheathe", out, -17)

# ---- What somebody wears

keys = [bit(p, above=350) for p in ("Vehicle_Truck_Keys_Interior_Mono_01", "Vehicle_Truck_Keys_Interior_Mono_03", "Vehicle_Car_Keys_Mono_02", "Vehicle_Car_Keys_Mono_04", "Weapons/weapon_pick_up")]
out = []
for i, x in enumerate(keys):
    a = (0.06, 3.43, 4.6, 7.3, 9.6)[i]
    coat = bit("Cloth_Winter_Coat", a, a + 0.45, above=150)
    out.append(ends(mix((shelf(pitch(x, -7), 3500, -5)[: int(0.45 * RATE)], -2), (coat, -7), (steel(Dice(110 + i), 520, 0.05, 4), -16, 0.015)), last=0.1))
put("armour", out, -20, -5)
coats = [(0.06, 0.55), (1.75, 2.25), (4.6, 5.05), (10.9, 11.4), (13.74, 14.3), (17.25, 18.0)]
put("cloth", [trim(high(load("Cloth_Winter_Coat", a, b), 110), -13, -40, 0.008, 0.06) for a, b in coats], -19, -5)

# ---- Down on the ground

drops = [bit(p, above=40) for p in ("Backpack_Medium", r"hit_muffled\.wav", "hit_muffled_2", "impact_heavy_dull_2", "drop_muffled")]
flops = (0.02, 0.62), (2.52, 3.1), (3.94, 4.3), (12.9, 13.5), (7.07, 7.75)
out = []
for i in range(5):
    dice = Dice(120 + i)
    big = dice.between(0.13, 0.2)
    flop = bit("Cloth_Coat", *flops[i], above=70)
    knees = low(gloves[(i + 3) % 10], 900)
    body = (pitch(drops[1 + i % 4], dice.between(-3, 0)), 0, big), (gloves[(i * 2) % 10], -3, big), (blow(dice, 0.07, 80, 42), -2, big)
    arm = low(gloves[(i + 5) % 10], 1400), -10, big + dice.between(0.09, 0.15)
    out.append(ends(mix((knees, -8), (flop, -6, 0.02), *body, arm, (flop, -9, big + 0.02)), last=0.08))
put("body-fall", out, -11, drive=1.8)

grit = [bit(r"DirtyGround_Jump_Land_0?%d" % n, above=120) for n in (1, 2, 3)]
out = []
for i in range(3):
    first, second = (bit("Cloth_Coat", a, a + 0.6, above=90) for a in ((5.45, 8.5), (7.07, 11.3), (9.85, 5.45))[i])
    bumps = (low(gloves[i], 700), -5, 0.09), (low(gloves[i + 4], 600), -6, 0.24)
    out.append(ends(mix((first, -3), (second, -3, 0.2), *bumps, (grit[i], -9, 0.07), (pitch(grit[(i + 1) % 3], 2), -8, 0.38)), last=0.08))
put("roll", out, -15)

# ---- Voices

NOX = "Voice_{}_{}_{}_Mono"


def voice(name, who, what, count, level, longest=0.9, version="V1"):
    files = find(NOX.format(who, version, what) + r"_\d+")
    put(name, alike(cries(files, longest), count), level, -3, 0.35)


def cries(files, longest):
    """Those that are one cry and not two."""
    sounds = [trim(high(load(f), 90), -22, -42, 0.003, 0.05) for f in files]
    return [x for x in sounds if len(x) < longest * RATE and envelope(x, 0.06)[: -int(0.1 * RATE)].min() > envelope(x, 0.06).max() * 0.012]


for name, who in (("man", "Male"), ("woman", "Female")):
    voice(f"{name}-strike", who, "Attack_Short" if name == "man" else "Attack", 5, -14)
    voice(f"{name}-hurt", who, "Hit_Short", 5, -13, 0.6)
    voice(f"{name}-die", who, "Pain", 3, -12, longest=1.3)
    voice(f"{name}-jump", who, "Jump", 4, -17)


def beast(x, tones, dice):
    """The same voice from a larger chest: lower, rough, with a growl under it."""
    x = norm(pitch(x, tones))
    t = np.arange(len(x)) / RATE
    rough = 1 + 0.55 * np.sin(TAU * np.cumsum(dice.near(38, 0.2) * (1 + 0.2 * np.sin(TAU * 3.1 * t))) / RATE)
    under = low(pitch(x, -7), 700)[: len(x)]
    under = np.pad(under, (0, len(x) - len(under)))
    return ends(shelf(mix((squeeze(x * rough, 2.2), 0), (norm(under), -5)), 2500, -5), 0.003, 0.08)


for name, what, count, level in (("strike", "Attack", 4, -12), ("hurt", "Hit", 4, -12), ("die", "Pain", 2, -11)):
    files = find(NOX.format("Male", "V2", what) + r"_\d+")
    sounds = alike(cries(files, 1.2), count)
    put(f"brute-{name}", [beast(x, -6 - i * 0.7, Dice(140 + i)) for i, x in enumerate(sounds)], level, -3, 0.35)

# ---- Bones

canes = [bit(p, above=250) for p in (r"bamboo_canes\.wav", "bamboo_canes_2", "bamboo_drop", r"extra/wood\.wav", "wood_2", "wood_on_wood")]
snap = bit("bone_snap", 0.4, 0.93, above=120)
out = [ends(mix((pitch(canes[i], (2, 3, 1, -1)[i]), 0), (pitch(canes[3 + i % 3], 4 + i), -5, 0.015), (gloves[i], -11)), last=0.05) for i in range(4)]
put("bones-hurt", out, -13)
out = []
for i in range(3):
    dice = Dice(150 + i)
    rest = [(pitch(canes[int(dice.between(0, 6))], dice.between(-2, 6)), -2 - 2.2 * k, 0.1 + 0.11 * k * dice.near(1, 0.3)) for k in range(6)]
    out.append(ends(mix((pitch(snap, i * 2 - 2), -2), (low(gloves[i], 700), -6, 0.05), *rest), last=0.08))
put("bones-die", out, -13)

report()
