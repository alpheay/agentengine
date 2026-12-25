"""Engines as loops for a pitch that follows the speed, what is heard beside them, and crashes."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "steps", "art"))
from sounds import *

PIECE = "sound/engines"
FOLDER = "sounds/engines/"
CAR = "Vehicle_Essential_Car/Vehicle_Car_"
TRUCK = "Vehicle_Essential_Truck/Vehicle_Truck_"


def put(name, sounds, level, peak=-3.0, quality=0.4, drive=0):
    sounds = [squeeze(norm(x), drive) for x in sounds] if drive else sounds
    takes(PIECE, FOLDER + name, sounds, level, peak, quality)


def endless(name, x, level, peak=-4.0, quality=0.3, cut=30):
    """A loop. Its filter goes around with it, so that the seam stays closed."""
    s = np.fft.rfft(x)
    f = np.fft.rfftfreq(len(x), 1 / RATE)
    x = np.fft.irfft(s / np.sqrt(1 + (cut / np.maximum(f, 0.1)) ** 6), len(x))
    x = x * db(level - loud(x, None))
    # Around the loop too, or the first samples would be another volume than the last.
    x = calm_seam(limit(np.tile(x, 3), peak)[len(x) : 2 * len(x)])
    write(PIECE, FOLDER + name, x, quality, kind="loop", top=peak + 1)


def closed(x, over=0.12):
    """The end goes over into the beginning, which takes that much away."""
    return loop(x, len(x) / RATE - over, over)


def middle(s, f, wide):
    """The shape of a spectrum without its lines."""
    at = np.log2(np.maximum(f, 15))
    grid = np.arange(at[0], at[-1], 0.05)
    k = np.clip(((at - at[0]) / 0.05).astype(int), 0, len(grid) - 1)
    sums = np.bincount(k, np.abs(s) ** 2, len(grid)), np.bincount(k, minlength=len(grid))
    level = np.interp(np.arange(len(grid)), np.nonzero(sums[1])[0], (sums[0] / np.maximum(sums[1], 1))[sums[1] > 0])
    wave = np.exp(-0.5 * (np.arange(-60, 61) * 0.05 / wide) ** 2)
    smooth = np.convolve(np.pad(level, 60, "edge"), wave / wave.sum(), "valid")
    return np.sqrt(np.interp(at, grid, smooth))


def faster(x, times, bright=0.0, wide=0.35):
    """The same engine at another speed: every line moves, the hollow of the car around it stays where it is."""
    y = turned(x, RATE * times, RATE)
    a, b = np.fft.rfft(x), np.fft.rfft(y)
    fa, fb = np.fft.rfftfreq(len(x), 1 / RATE), np.fft.rfftfreq(len(y), 1 / RATE)
    old, now = middle(a, fa, wide), middle(b, fb, wide)
    gain = np.interp(fb, fa, old) / np.maximum(now, 1e-9)
    gain = np.clip(gain, 0.05, 12) * (1 + (fb / 700) ** 2) ** (bright / 12)
    return norm(np.fft.irfft(b * gain, len(y)))


def around(x, y):
    """Another loop as often as it goes into this one, turned a little faster or slower for that."""
    count = max(1, round(len(x) / len(y)))
    return np.tile(turned(y, RATE * len(y) * count / len(x), RATE), count + 1)[: len(x)]


# ---- A car, from idle to as fast as it can. Written beside each: at what speed of the engine it was recorded.

idle = closed(high(load(CAR + "Engine_Idle_Exterior_Loop_Mono_02"), 28))
fast_ = [closed(high(load(CAR + "Engine_2000_RPM_%s_Exterior" % p), 28)) for p in ("Front", "Rear")]


def both(front, rear):
    """The engine in front and the exhaust at the back."""
    return norm(mix((norm(front), -3), (around(front, norm(rear)), 0)))


high_ = both(*fast_)[: int(8 * RATE)]
whole = closed(idle[: int(8 * RATE)])
endless("car-idle", whole, -17)  # 750 turns in a minute.
endless("car-low", faster(whole, 1.55, 0.5), -16)  # 1170
endless("car-middle", closed(high_), -15.5)  # 1710
endless("car-high", faster(closed(high_), 1.75, 1), -15)  # 3000
endless("car-top", faster(closed(both(*fast_)), 3.0, 1.5), -14.5)  # 5130

truck = one(load(TRUCK + "Idle_Exterior_Front_Loop_Stereo_01", mono=False))
truck = closed(high(truck, 28))[: int(9 * RATE)]
endless("truck-idle", closed(truck), -16)
endless("truck-middle", faster(closed(truck), 1.6, 0.5), -15)
endless("truck-high", faster(closed(truck), 2.5, 1), -14.5)

for name, file in (("kart", "kenney/.*Racing/engine\\."), ("motorbike", "engine-motorcycle")):
    x = one(load(file, mono=False, rate=44100))
    x = turned(seam(x), 44100, RATE)
    endless(name + "-low", x, -15.5)
    endless(name + "-high", faster(x, 2.0, 0.5), -14.5)

# ---- Tyres, wind

skid = load("kenney/.*Racing/skid")
endless("skid", skid, -15, quality=0.35, cut=150)
rough = one(load(TRUCK + "Drive_Dirty_Ground_Exterior_Loop_Stereo", mono=False))
endless("wheels-gravel", closed(high(rough, 60)), -18)
road = one(load(TRUCK + "Drive_Exterior_Loop_Stereo_01", mono=False))


def noise_loop(dice, long, curve):
    """Noise of any colour that has no seam at all, because it is made of the tones that fit into the loop."""
    n = int(long * RATE)
    f = np.fft.rfftfreq(n, 1 / RATE)
    s = curve(np.maximum(f, 1)) * np.exp(1j * dice.own.uniform(0, TAU, len(f)))
    return norm(np.fft.irfft(s, n))


def hump(f, hz, wide):
    return np.exp(-0.5 * (np.log2(f / hz) / wide) ** 2)


def sway(dice, n, count, depth):
    """Up and down a few times in the loop, without a step at the seam."""
    t = np.arange(n) / n
    x = sum(np.sin(TAU * (k * t + dice.between(0, 1))) / k**0.5 for k in range(1, count + 1))
    return 1 + depth * x / np.abs(x).max()


tyres = noise_loop(Dice(1), 5, lambda f: (hump(f, 650, 1.0) + 0.5 * hump(f, 130, 0.8) + 0.12 * hump(f, 2600, 0.8)) / f**0.25)
endless("wheels-road", mix((tyres * sway(Dice(2), len(tyres), 9, 0.12), 0), (norm(around(tyres, closed(high(road, 60)))), -8)), -18)
gale = noise_loop(Dice(3), 6, lambda f: hump(f, 420, 1.3) / f**0.4)
hiss = noise_loop(Dice(4), 6, lambda f: hump(f, 2400, 0.9) / f**0.4)
endless("wind-rush", mix((gale * sway(Dice(5), len(gale), 7, 0.35), 0), (hiss * sway(Dice(6), len(gale), 11, 0.5), -11)), -17)

# ---- What flies


def tones(dice, long, lines, jitter=0.0):
    """Lines of hertz and volume that fit into the loop. With some jitter each is a narrow band."""
    n = int(long * RATE)
    t = np.arange(n) / RATE
    out = np.zeros(n)
    for hz, volume in lines:
        k = round(hz * long)
        turn = sum(np.sin(TAU * (m * t / long + dice.between(0, 1))) for m in (3, 7, 11, 17)) * jitter * hz * long / 40
        out += volume * np.sin(TAU * (k * t / long + dice.between(0, 1)) + turn)
    return norm(out)


roar = noise_loop(Dice(10), 6, lambda f: (hump(f, 170, 1.0) + 0.35 * hump(f, 900, 1.1)) / f**0.3)
crackle = noise_loop(Dice(11), 6, lambda f: hump(f, 1500, 1.0) / f**0.3)
crackle = norm(crackle * np.abs(noise_loop(Dice(12), 6, lambda f: hump(f, 28, 0.7))) ** 1.5)
endless("thruster", mix((roar, 0), (crackle, -9)), -15)
whine = tones(Dice(13), 6, [(2350, 1), (3170, 0.6), (4700, 0.35), (1175, 0.3)], 0.004)
blow = noise_loop(Dice(14), 6, lambda f: (hump(f, 300, 1.3) + 0.6 * hump(f, 1900, 1.0)) / f**0.3)
endless("jet", mix((blow, 0), (roar, -4), (whine, -20)), -15)
# Four propellers that are never quite as fast as each other, two blades each.
motors = [tones(Dice(20 + i), 5, [(f * k, 1 / k**0.8) for k in range(1, 14)], 0.0022) for i, f in enumerate((174, 178.2, 183.4, 187))]
swirl = noise_loop(Dice(25), 5, lambda f: hump(f, 1800, 1.1) / f**0.3)
gate = norm(sum(motors)) ** 2
endless("rotors", mix(*[(m, -8) for m in motors], (swirl * (0.4 + gate), -9)), -17, cut=90)
hum = tones(Dice(30), 6, [(55, 1), (55.5, 0.8), (82.5, 0.5), (110, 0.6), (165, 0.35), (220.3, 0.25), (330, 0.12)], 0.002)
shine = noise_loop(Dice(31), 6, lambda f: hump(f, 700, 0.5))
endless("hover", mix((hum * sway(Dice(32), len(hum), 5, 0.2), 0), (shine * sway(Dice(33), len(hum), 8, 0.4), -14)), -17)
# A blade that comes past eleven times in a second.
n = int(4 * RATE)
t = np.arange(n) / RATE
beat = (11 * t) % 1
slap = noise_loop(Dice(40), 4, lambda f: (hump(f, 95, 0.9) + 0.25 * hump(f, 700, 1.1)) / f**0.2) * (0.12 + np.exp(-beat / 0.16) * np.minimum(1, beat / 0.03))
turbine = tones(Dice(41), 4, [(1240, 1), (1860, 0.5), (3720, 0.3)], 0.003)
endless("helicopter", mix((norm(slap), 0), (roar[:n] * 0 + noise_loop(Dice(42), 4, lambda f: hump(f, 500, 1.2) / f**0.3), -13), (turbine, -25)), -15.5)

# ---- Once

put("car-start", [ends(mix((bit(CAR + "Start_Engine_Exterior", above=60), 0), (shape(norm(faster(whole, 1.6, 1))[: int(1.1 * RATE)], [(0, 0), (0.12, 1), (0.5, 0.5), (1.1, 0)]), -5, 0.66)), last=0.3)], -14)
put("car-stop", [ends(bit(CAR + "Stop_Engine_Exterior", above=45, longest=1.2), last=0.3)], -17)
horn = [bit(CAR + "Horn_Exterior", above=120)]
put("horn", horn + [pitch(horn[0], -3), pitch(horn[0], 2)], -11, -3)
put("gear", [ends(mix((bit(CAR + "Hand_Brake_Mono_0?%d" % (i + 1), above=120, longest=0.12), -4), (bit(TRUCK + "Buttons_Interior_Mono_0?%d" % (3 * i + 1), above=90, longest=0.12), -6, 0.05)), last=0.03) for i in range(3)], -20)
out = []
for i in range(3):
    dice = Dice(50 + i)
    x = moving(dice.noise(1.3), [(0, 300), (0.15, dice.near(2600)), (0.8, 1500), (1.3, 700)], 0.8)
    low__ = moving(dice.noise(1.3), [(0, 90), (0.2, 260), (1.3, 120)], 0.8)
    out.append(ends(mix((norm(shape(x, [(0, 0.3), (0.06, 1), (0.6, 0.6), (1.3, 0)])), -3), (norm(shape(low__, [(0, 0.4), (0.05, 1), (1.3, 0)])), 0)), 0.002, 0.3))
put("boost", out, -11, -2.5, drive=1.5)

metal = [bit("metal_clang", above=150), bit("Truck_Trunk_Closing_Mono_0?1", above=60, longest=0.5), bit("industrial_door_close", above=60, longest=0.6), bit("Truck_Back_Door_Closing_Exterior_Mono_0?2", above=60, longest=0.5)]
glass = [bit("window-hit-1", above=300), bit("western-fps-2d/sounds/glass-breaking-1", above=300), bit("window-hit-2", above=300), bit("western-fps-2d/sounds/glass-breaking-2", above=300)]


def crash(i, seed, hard):
    dice = Dice(seed + i)
    t = seconds(0.5)
    crunch = norm(low(dice.noise(0.5), 3500) * np.exp(-t / (0.05 + 0.05 * hard)) * (0.5 + 0.5 * np.abs(norm(low(dice.noise(0.5), 90)))))
    boom = norm(fall(sweep(t, [(0, 120), (0.06, 62), (0.5, 48)]), 0.07) * np.minimum(1, t / 0.0015))
    layers = [(crunch, -2), (boom, -1), (pitch(metal[(i + 1) % 4], dice.between(-4, 0)), -2), (fall(pitch(metal[0], dice.between(-7, -2)), 0.12), -9, 0.01)]
    if hard:
        layers += [(pitch(metal[(i + 2) % 4], -3), -6, dice.near(0.11)), (glass[i % 4][: int(0.8 * RATE)], -10, 0.05), (pitch(metal[(i + 3) % 4], 2), -13, dice.near(0.3))]
    return ends(mix(*layers), 0.0005, 0.15)


put("crash", [crash(i, 60, 1) for i in range(4)], -7.5, -1.5, drive=2)
put("bump", [ends(crash(i, 70, 0)[: int(0.4 * RATE)], 0.0005, 0.12) for i in range(4)], -12, -3, drive=1.4)

report()
