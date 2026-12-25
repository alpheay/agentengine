"""Bows, guns, lasers, spells, and what they hit."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "steps", "art"))
from sounds import *

PIECE = "sound/shots"
FOLDER = "sounds/shots/"
WEST = "western-fps-2d/sounds/"


def put(name, sounds, level, peak=-3.0, quality=0.4, drive=0):
    sounds = [squeeze(norm(x), drive) for x in sounds] if drive else sounds
    takes(PIECE, FOLDER + name, sounds, level, peak, quality)


def blow(dice, long, top, bottom):
    t = seconds(long * 7)
    return norm(fall(sweep(t, [(0, dice.near(top)), (long, dice.near(bottom)), (long * 7, bottom * 0.9)]), long) * np.minimum(1, t / 0.001))


# ---- Bow and arrow

creaks = [bit("wood_creak_2", a, b, above=250) for a, b in ((0.2, 1.0), (1.2, 1.95), (3.3, 4.2))]
stretch = [bit("Cloth_Coat", a, a + 0.6, above=300) for a in (5.45, 8.5, 11.3)]
out = []
for i in range(3):
    dice = Dice(10 + i)
    t = seconds(0.62)
    # The string pulls harder and harder: ticks that follow each other faster, and higher.
    ticks = np.zeros(len(t))
    at = 0.03
    while at < 0.58:
        n = int(at * RATE)
        tick = rings(seconds(0.012), [(dice.near(900 + 1500 * at, 0.3), 1, 0.002), (dice.near(2600, 0.3), 0.6, 0.0012)])
        ticks[n : n + len(tick)] += tick[: len(ticks) - n] * dice.between(0.3, 1) * (0.4 + at)
        at += dice.near(0.034 - 0.03 * at, 0.4)
    wood = shape(pitch(creaks[i], 3 + i)[: len(t)], [(0, 0.2), (0.5, 1), (0.62, 0.3)])
    hand = shape(stretch[i][: len(t)], [(0, 1), (0.25, 0.5), (0.6, 0.8)])
    out.append(ends(mix((norm(ticks), -4), (wood, -5), (hand, -7)), 0.01, 0.08))
put("bow-draw", out, -21, -5)

twang = bit("elastic_twang", above=70)
glove = [bit("Boxing Glove", a, a + 0.3, above=50, longest=0.2) for a in (0.13, 1.18, 27.95, 28.62, 35.9)]
loose = bit("chequered/Other/snap", above=300)
wind = bit(WEST + "arrow", above=300)
out = []
for i in range(5):
    dice = Dice(20 + i)
    t = seconds(0.3)
    f = dice.near(112, 0.06)
    # The string stops at the bow: a few partials that are gone at once.
    string = rings(t, [(f * k, 1 / k**0.7, 0.055 / k**0.6) for k in (1, 2, 3.02, 4.05, 5.1, 6.2, 8.4)], dice)
    air = moving(dice.noise(0.3), [(0, dice.near(5200)), (0.08, dice.near(3400)), (0.3, 1300)], 0.5)
    air = shape(air, [(0, 0), (0.012, 1), (0.1, 0.35), (0.3, 0)]) * (1 + 0.5 * np.sin(TAU * dice.near(74) * t))
    parts_of_it = (norm(string), -3), (pitch(twang, dice.between(-7, -3)), -7), (low(glove[i], 1200), -5), (pitch(loose, -6 + i), -13)
    out.append(ends(mix(*parts_of_it, (norm(air), -8, 0.004), (pitch(wind, 2 + i * 0.7), -11, 0.0)), last=0.08))
put("bow-shoot", out, -13, drive=1.8)

out = []
for i in range(4):
    dice = Dice(30 + i)
    t = seconds(0.42)
    # It comes, and goes lower as it leaves.
    air = moving(dice.noise(0.42), [(0, 3600), (0.17, dice.near(4200)), (0.24, dice.near(2300)), (0.42, 1200)], 0.4)
    air = shape(air, [(0, 0), (0.1, 0.25), (0.19, 1), (0.25, 0.5), (0.42, 0)]) * (1 + 0.6 * np.sin(TAU * dice.near(88) * t))
    out.append(ends(mix((norm(air), 0), (pitch(wind, 4 - i), -9, 0.06)), 0.02, 0.08))
put("arrow-fly", out, -18)

cork = bit("cork_stabbed", 0.08, above=60)
woods = [bit(p, above=90, longest=0.17) for p in ("baseball_bat_on_wood", "wood_small_hollow", "Materials/wood_small_drop", r"extra/wood\.wav")]


def shaft(dice, hz):
    """The arrow shakes in what it has hit."""
    t = seconds(0.3)
    shake = np.sin(TAU * dice.near(hz) * t) + 0.5 * np.sin(TAU * dice.near(hz * 2.9) * t)
    return norm(fall(shake * (0.55 + 0.45 * np.sin(TAU * dice.near(31, 0.2) * t)), 0.06) * np.minimum(1, t / 0.004))


out = []
for i in range(5):
    dice = Dice(40 + i)
    knock = pitch(woods[i % 4][: int(0.16 * RATE)], dice.between(-6, -1))
    parts_of_it = (pitch(cork, dice.between(-1, 3)), -1), (knock, -2), (low(glove[i], 900), -5), (shaft(dice, 128), -9, 0.006)
    out.append(ends(mix(*parts_of_it, (high(pitch(loose, -3), 1500), -15)), last=0.06))
put("arrow-hit", out, -11.5, drive=2)

# ---- Guns

guns = [bit(WEST + r"gun-%d\.ogg" % n, above=45, till=-40) for n in (1, 2, 3, 4, 5)]
tap = bit("metal_blunt_tap", above=500)


def blast(long, hard):
    """The wave of a shot: up at once, below zero, and back. A longer one is a larger gun."""
    t = seconds(long * 12)
    return norm((1 - t / long) * np.exp(-hard * t / long) * np.minimum(1, t / 0.0002))


def shot(dice, gun, crack, body, tail, sub, bright, slide=None, tones=0.0, place=0.35):
    """A shot in the open: wave, gas, the push in the chest, and what comes back from the houses."""
    t = seconds(0.5)
    gas = norm(low(dice.noise(0.5), bright) * np.exp(-t / dice.near(body)))
    push = norm(low(dice.noise(0.5), 420) * np.exp(-t / dice.near(body * 2.6)))
    layers = [
        (blast(crack, 1.3), 0),
        (gas, -1.5, 0.0004),
        (push, -3, 0.001),
        (blow(dice, sub[2], sub[0], sub[1]), -2, 0.0005),
        (pitch(gun, tones + dice.between(-1, 1)), -3.5, 0.0005),
    ]
    if slide:
        layers += [(pitch(tap, dice.between(-3, 3)), slide, dice.near(0.052)), (pitch(tap, dice.between(3, 7)), slide - 2, dice.near(0.083))]
    x = squeeze(norm(mix(*layers)), 2.4)
    x = echo(x, dice.near(tail), 2600, -15, dice, dice.near(place * 0.08))
    # One wall far away answers.
    return ends(mix(x, (low(x, 1500)[: int(0.25 * RATE)], -24, dice.near(place * 0.4))), 0.0005, 0.2)


out = [shot(Dice(50 + i), guns[(4, 0, 4, 1, 0)[i]], 0.0011, 0.016, 0.3, (190, 75, 0.035), 6500, -21, 1) for i in range(5)]
put("shoot", [x[: int(0.75 * RATE)] for x in [ends(y, 0.0005, 0.3) for y in out]], -7, -1.5)
out = [shot(Dice(60 + i), guns[(2, 3, 2, 3)[i]], 0.0017, 0.028, 0.75, (140, 48, 0.06), 9000, None, 0, 0.7) for i in range(4)]
put("rifle", out, -7.2, -1.2)
out = [shot(Dice(70 + i), guns[(3, 1, 3, 2)[i]], 0.0029, 0.045, 0.6, (105, 38, 0.09), 4800, None, -5, 0.6) for i in range(4)]
put("shotgun", out, -5, -1.2)
out = [shot(Dice(80 + i), guns[4], 0.0009, 0.011, 0.16, (210, 95, 0.022), 7500, -17, 2 + i * 0.4, 0.2) for i in range(6)]
put("smg", [ends(x[: int(0.32 * RATE)], 0.0005, 0.12) for x in out], -8.5, -2)

click = [bit("Truck_Buttons_Interior_Mono_0?%d" % n, above=400) for n in (1, 5, 8)]
handle = [bit("Vehicle_Car_Hand_Brake_Mono_0?%d" % n, above=300, longest=0.12) for n in (1, 2, 3)]
load_ = bit(WEST + "reload", above=150)
switch = [bit("light_switch_on", above=300), bit("light_switch_off", above=300), bit("UI/click_double_off_2", above=300)]
put("gun-empty", [ends(mix((switch[i], -2), (pitch(tap, 5 + i)[: int(0.05 * RATE)], -12)), last=0.02) for i in range(3)], -20, -5)
half = int(0.22 * RATE)
shift = bit("chequered/Weapons/weapon_equip_short", above=250)
outs, ins, cocks = [], [], []
for i in range(3):
    outs.append(ends(mix((pitch(switch[i], -3), 0), (pitch(shift, -2 + i)[: int(0.16 * RATE)], -9, 0.03)), last=0.05))
    ins.append(ends(mix((pitch(shift, -4 + i)[: int(0.12 * RATE)], -10), (pitch(switch[(i + 1) % 3], -5), -1, 0.09), (low(glove[i], 1000), -9, 0.09), (pitch(tap, -2)[: int(0.05 * RATE)], -10, 0.092)), last=0.05))
    cocks.append(ends(mix((pitch(handle[i], -2), -3), (pitch(tap, 1 + i)[: int(0.06 * RATE)], -7, 0.012), (pitch(switch[i], -2), -1, 0.13), (pitch(tap, 4)[: int(0.06 * RATE)], -5, 0.135)), last=0.05))
put("magazine-out", outs, -18, -4)
put("magazine-in", ins, -16.5, -4)
put("gun-cock", cocks, -16.5, -4)
put("reload", [ends(mix((norm(outs[i]), -3), (norm(ins[i]), -1, 0.42 + 0.03 * i), (norm(cocks[i]), -1, 0.86 + 0.04 * i)), last=0.05) for i in range(3)], -16.5, -4)

out = []
for i in range(4):
    dice = Dice(90 + i)
    x, at, gap, volume = np.zeros(int(0.7 * RATE)), 0.0, dice.near(0.13), 0.0
    f = dice.near(3300, 0.08)
    for k in range(5):
        ping = rings(seconds(0.12), [(f, 1, 0.03), (f * 1.52, 0.7, 0.022), (f * 2.31, 0.6, 0.016), (f * 3.4, 0.3, 0.008)], dice)
        x = mix(x, (norm(ping), volume, at))
        at, gap, volume = at + gap, gap * dice.near(0.62), volume - 3.5
    out.append(ends(trim(x, -30, -44), 0.0005, 0.04))
put("shell", out, -23, -8)

# ---- What a shot hits

stone = [bit(p, above=250, longest=0.09) for p in ("brick_on_brick", "stone_on_stone", "bricks_drop", "bricks_crunchy")]
clang = bit("Materials/metal_clang", above=300)
dirt = [bit(p, above=80, longest=0.2) for p in ("land_in_dirt", "land_in_sand", "shovel_dig")]


def crumbs(dice, long, hz, count):
    """Small things that fall down again."""
    out = np.zeros(int((long + 0.05) * RATE))
    for _ in range(count):
        n = int(min(long, abs(dice.own.normal(0, long / 2.2))) * RATE)
        bit_ = rings(seconds(0.012), [(dice.near(hz, 0.5), 1, 0.0025), (dice.near(hz * 2.3, 0.4), 0.5, 0.0015)])
        out[n : n + len(bit_)] += bit_ * dice.between(0.1, 1) ** 2
    return norm(shape(out, [(0, 1), (long, 0.15), (long + 0.05, 0)]))


def tick(dice, bright=9000):
    t = seconds(0.03)
    return norm(low(dice.noise(0.03), bright) * np.exp(-t / 0.004))


out = [ends(mix((tick(Dice(100 + i)), 0), (pitch(stone[i], 2 - i), -3), (crumbs(Dice(104 + i), 0.3, 3200, 40), -9, 0.02), (blow(Dice(i), 0.02, 240, 120), -6)), last=0.05) for i in range(4)]
put("bullet-stone", out, -13, drive=1.6)
out = [ends(mix((tick(Dice(110 + i), 12000), -2), (fall(pitch(clang, (3, 0, 5, -3)[i]), 0.09), -2), (blow(Dice(i), 0.02, 420, 260), -7)), last=0.08) for i in range(4)]
put("bullet-metal", out, -13, drive=1.4)
out = [ends(mix((tick(Dice(120 + i)), -3), (pitch(woods[i % 3], (-2, 2, 0)[i % 3] - i // 3), 0), (crumbs(Dice(124 + i), 0.18, 1500, 25), -10, 0.015), (blow(Dice(i), 0.02, 260, 140), -5)), last=0.05) for i in range(4)]
put("bullet-wood", out, -13, drive=1.6)
out = [ends(mix((tick(Dice(130 + i), 3500), -5), (pitch(dirt[i], 1 - i), 0), (crumbs(Dice(134 + i), 0.3, 900, 60), -10, 0.03), (blow(Dice(i), 0.03, 170, 90), -3)), last=0.05) for i in range(3)]
put("bullet-dirt", out, -13.5, drive=1.6)
out = []
for i in range(4):
    dice = Dice(140 + i)
    t = seconds(0.55)
    top = dice.near(3900, 0.25)
    whine = sweep(t, [(0, top), (0.12, top * 1.08), (0.55, top * dice.between(0.35, 0.5))]) + 0.35 * sweep(t, [(0, top * 2.02), (0.55, top * 0.8)])
    whine = whine * (1 + 0.45 * np.sin(TAU * np.cumsum(np.interp(t, [0, 0.55], [dice.near(95), 40])) / RATE))
    whine = shape(norm(whine), [(0, 0), (0.015, 1), (0.2, 0.5), (0.55, 0)])
    air = shape(moving(dice.noise(0.55), [(0, 5000), (0.55, 1500)], 0.5), [(0, 0), (0.02, 1), (0.55, 0)])
    out.append(ends(mix((tick(dice, 11000), -1), (pitch(stone[i], 4), -7), (whine, -8, 0.004), (norm(air), -11, 0.004)), 0.0005, 0.1))
put("ricochet", out, -14)

# ---- Lasers

put("laser", [trim(high(load(f), 60), -5, -44, 0.004, 0.12, 0.6) for f in find("lentikula/Laser Pistol")], -10.5, -3)
put("laser-heavy", [trim(high(load(f), 45), -4, -44, 0.004, 0.25, 1.1) for f in find("lentikula/Laser Rifle")], -9, -2.5)
out = []
for i in range(4):
    dice = Dice(150 + i)
    t = seconds(0.35)
    zap = sweep(t, [(0, dice.near(3800)), (0.05, dice.near(900)), (0.35, 160)], "saw")
    zap = low(fall(zap, 0.04), 7000)
    fizz = high(dice.noise(0.35), 2500) * np.exp(-t / 0.07) * (dice.noise(0.35) > 0.1)
    out.append(ends(mix((tick(dice), 0), (norm(zap), -3), (norm(fizz), -8), (blow(dice, 0.03, 260, 110), -4)), 0.0005, 0.08))
put("laser-hit", out, -13, drive=1.5)

# ---- Explosions

big = [bit(WEST + r"explosion-%d" % n, above=28, till=-42) for n in (1, 2, 3)] + [bit("EXPLMisc", above=28, till=-36, longest=2.6)]
rubble = [bit(p, above=120) for p in ("bricks_drop", "bricks_pile", "wooden_door_break", "bricks_crunchy")]
out, far, small = [], [], []
for i in range(4):
    dice = Dice(160 + i)
    t = seconds(2.2)
    roll_ = norm(low(dice.noise(2.2), 190, 4) * np.exp(-t / 0.55) * np.minimum(1, t / 0.02))
    gas = norm(moving(dice.noise(1.4), [(0, 2600), (0.12, 900), (0.6, 260), (1.4, 120)], 1.3) * np.exp(-seconds(1.4) / 0.28))
    layers = (blast(0.006, 1.2), -2), (big[i], -1, 0.001), (gas, -2, 0.001), (roll_, -4), (blow(dice, 0.22, 78, 26), -1)
    debris = (crumbs(dice, 1.1, 1700, 90), -21, 0.25), (rubble[i], -19, dice.near(0.42)), (pitch(rubble[(i + 1) % 4], -3), -23, dice.near(0.7))
    x = mix(*layers)
    out.append(ends(mix(squeeze(norm(x), 2.4), *debris), 0.0005, 0.6))
    far.append(ends(low(squeeze(norm(mix((roll_, 0), (low(big[i], 500), -2, 0.01), (blow(dice, 0.25, 60, 28), -3))), 1.8), 420), 0.004, 0.7))
    t = seconds(0.6)
    puff = norm(low(dice.noise(0.6), 3800) * np.exp(-t / 0.05))
    small.append(ends(mix((blast(0.003, 1.2), 0), (puff, -1), (pitch(big[i], 5)[: int(0.6 * RATE)], -3), (blow(dice, 0.07, 130, 50), -2), (crumbs(dice, 0.4, 2300, 40), -18, 0.1)), 0.0005, 0.2))
put("explosion", out, -4.5, -1)
put("explosion-far", far[:3], -13, -4)
put("explosion-small", small, -7.5, -1.5, drive=2)

out = []
for i in range(3):
    dice = Dice(170 + i)
    t = seconds(1.3)
    jet = moving(dice.noise(1.3), [(0, 700), (0.1, 1900), (0.6, 1300), (1.3, 500)], 0.9)
    jet = shape(jet, [(0, 0.4), (0.03, 1), (0.4, 0.55), (1.3, 0)]) * (1 + 0.3 * low(dice.noise(1.3), 60) * 6)
    out.append(ends(mix((norm(jet), 0), (blast(0.003, 1.3), -3), (blow(dice, 0.08, 130, 55), -3), (pitch(big[1], 3)[: int(0.5 * RATE)], -9)), 0.0005, 0.4))
put("rocket", out, -9, -2, drive=1.6)

# ---- Spells

fire = [bit("chequered/Environment/fire_lighting", above=60), bit("Ambiance_Fire_Big_Loop", 3.0, 4.2, above=60), bit("Ambiance_Firecamp_Medium", 8.0, 9.2, above=80)]
glass = [bit(p, above=300) for p in ("glass_ping_big", "glass_ping_small", WEST + "glass-breaking-1", WEST + "glass-breaking-2")]


def bells(dice, notes, gap, long, sharp=1.0):
    """Notes of a small bell, one after the other."""
    out = np.zeros(1)
    for k, n in enumerate(notes):
        hz = 440 * 2 ** ((n - 69) / 12)
        ring = rings(seconds(long * 4), [(hz, 1, long), (hz * 2.003, 0.45 * sharp, long * 0.6), (hz * 2.99, 0.22 * sharp, long * 0.4), (hz * 5.42, 0.12 * sharp, long * 0.16)], dice)
        out = mix(out, (ring, -0.6 * k, gap * k))
    return norm(out)


def rise(dice, long, points, wide=0.5):
    x = moving(dice.noise(long), points, wide)
    return norm(x)


out = []
for i in range(4):
    dice = Dice(180 + i)
    air = shape(rise(dice, 0.7, [(0, 600), (0.18, dice.near(3600)), (0.7, 1500)], 0.45), [(0, 0.1), (0.1, 1), (0.3, 0.5), (0.7, 0)])
    notes = ((74, 81, 86), (76, 83, 88), (72, 79, 84), (77, 84, 89))[i]
    hum = shape(sweep(seconds(0.5), [(0, 180), (0.12, 420), (0.5, 240)], "saw"), [(0, 0), (0.05, 1), (0.5, 0)])
    out.append(ends(mix((air, -2), (bells(dice, notes, 0.035, 0.14), -5, 0.03), (norm(low(hum, 1400)), -9), (blow(dice, 0.05, 160, 80), -8)), 0.004, 0.2))
put("spell", out, -13)
out = []
for i in range(4):
    dice = Dice(190 + i)
    notes = ((86, 79, 74), (88, 81, 76), (84, 77, 72), (89, 82, 77))[i]
    out.append(ends(mix((tick(dice, 8000), -4), (blow(dice, 0.06, 210, 70), -2), (bells(dice, notes, 0.018, 0.1), -4), (shape(rise(dice, 0.5, [(0, 4200), (0.5, 500)], 0.6), [(0, 1), (0.5, 0)]), -5)), 0.0005, 0.12))
put("spell-hit", out, -11.5, drive=1.4)
out = []
for i in range(3):
    dice = Dice(200 + i)
    air = shape(rise(dice, 1.0, [(0, 300), (0.12, dice.near(1300)), (0.5, 700), (1, 260)], 0.8), [(0, 0.2), (0.09, 1), (0.35, 0.45), (1, 0)])
    out.append(ends(mix((air, 0), (shape(fire[i][: RATE], [(0, 0.3), (0.1, 1), (1, 0)]), -5), (blow(dice, 0.1, 120, 55), -5), (crumbs(dice, 0.7, 2200, 50), -20, 0.1)), 0.003, 0.2))
put("fireball", out, -11.5)
out = []
for i in range(3):
    dice = Dice(210 + i)
    out.append(ends(mix((small[i], -1), (shape(fire[(i + 1) % 3][: RATE], [(0, 1), (0.9, 0)]), -8, 0.03), (crumbs(dice, 0.8, 2600, 70), -17, 0.05)), 0.0005, 0.25))
put("fireball-hit", out, -8.5, -2, drive=1.5)
out = []
for i in range(4):
    dice = Dice(220 + i)
    shards = [(pitch(glass[int(dice.between(0, 2))], dice.between(3, 14)), dice.between(-16, -7), dice.between(0.0, 0.22)) for _ in range(9)]
    crack = crumbs(dice, 0.25, 4800, 60)
    out.append(ends(mix((tick(dice, 14000), -3), (pitch(glass[2 + i % 2], 4 - i), -8), (crack, -5), (high(rise(dice, 0.5, [(0, 7000), (0.5, 3000)], 0.5), 2000) * np.exp(-seconds(0.5) / 0.12), -8), *shards), 0.0005, 0.25))
put("ice", [x[: int(1.1 * RATE)] for x in [trim(y, -30, -44, 0.0005, 0.2, 1.1) for y in out]], -13)
out = []
for i in range(3):
    dice = Dice(230 + i)
    t = seconds(1.4)
    sparks = np.zeros(len(t))
    at = 0.0
    while at < 0.55:
        n = int(at * RATE)
        s = dice.noise(0.006) * np.exp(-seconds(0.006) / 0.0012)
        sparks[n : n + len(s)] += s * dice.between(0.3, 1) * np.exp(-at / 0.3)
        at += abs(dice.own.exponential(0.004 + 0.03 * at))
    buzz = sweep(t, [(0, dice.near(118)), (1.4, 96)], "saw") * np.exp(-t / 0.13)
    thunder = low(dice.noise(1.4), 260, 4) * np.exp(-t / 0.35)
    x = mix((blast(0.0016, 1.2), 0), (norm(high(sparks, 900)), -2), (norm(high(buzz, 400)), -10), (norm(thunder), -5), (blow(dice, 0.09, 140, 42), -4))
    out.append(ends(x, 0.0003, 0.4))
put("lightning", out, -8.5, -1.8, drive=2)
out = []
for i in range(3):
    dice = Dice(240 + i)
    notes = ((72, 76, 79, 84, 88), (74, 78, 81, 86, 90), (69, 73, 76, 81, 85))[i]
    air = shape(rise(dice, 1.3, [(0, 1200), (0.6, 4200), (1.3, 5200)], 0.4), [(0, 0), (0.4, 1), (1.3, 0)])
    t = seconds(1.4)
    pad = sum(np.sin(TAU * 440 * 2 ** ((n - 12 - 69) / 12) * t + k) for k, n in enumerate(notes[:3])) * np.minimum(1, t / 0.15) * np.exp(-t / 0.5)
    out.append(ends(mix((bells(dice, notes, 0.085, 0.3, 0.7), -2), (air, -15), (norm(pad), -8)), 0.004, 0.35))
put("heal", out, -14)
out = []
for i in range(2):
    dice = Dice(250 + i)
    t = seconds(1.5)
    swell = shape(moving(dice.noise(0.95), [(0, 200), (0.95, 1800)], 0.8), [(0, 0), (0.6, 0.35), (0.9, 1), (0.95, 0)])
    dark = sum(np.sin(TAU * hz * t * (1 + 0.002 * k)) for k, hz in enumerate((55, 82.4, 110.3, 131, 164.6)))
    dark = norm(shape(squeeze(norm(dark), 2.5), [(0, 0), (0.85, 0.8), (0.95, 1), (1.5, 0)]))
    out.append(ends(mix((norm(swell), -2), (dark, -6), (squeeze(norm(big[i]), 1.5)[: RATE], -5, 0.9), (bells(dice, (62, 65, 69), 0.03, 0.35), -9, 0.9)), 0.02, 0.4))
put("summon", out, -11)

report()
