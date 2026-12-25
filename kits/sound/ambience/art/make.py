"""Places as loops, and single sounds that come now and then on top of them."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "steps", "art"))
from sounds import *

PIECE = "sound/ambience"
FOLDER = "sounds/ambience/"


def bed(name, x, level, cut=35, quality=0.22, peak=-3.0, above=None):
    """A loop that is closed already. Its filter goes around with it."""
    s = np.fft.rfft(x, axis=0)
    f = np.maximum(np.fft.rfftfreq(len(x), 1 / RATE), 0.1)
    gain = 1 / np.sqrt(1 + (cut / f) ** 8)
    if above:
        hz, more = above
        gain = gain * db(more * f**2 / (f**2 + hz**2))
    x = np.fft.irfft(s * (gain if x.ndim == 1 else gain[:, None]), len(x), axis=0)
    x = x * db(level - loud(x, None))
    x = limit(np.concatenate([x, x, x]), peak, back=0.2)[len(x) : 2 * len(x)]
    write(PIECE, FOLDER + name, calm_seam(x), quality, kind="loop", top=peak + 1)


def put(name, sounds, level, peak=-4.0, quality=0.4):
    takes(PIECE, FOLDER + name, sounds, level, peak, quality)


def cut(pattern, start, long, over=2.0):
    return loop(load(pattern, start, start + long + over + 0.1, mono=False), long, over)


NOX = "Nature_Essentials_NOX_SOUND/Ambiance_"
bed("forest", cut(NOX + "Forest_Birds", 0, 26), -21, cut=120)
bed("meadow", cut("Ambiance_Nature_Meadow_Birds_Flies", 0, 26), -21, cut=120)
bed("forest-night", cut("AMBInsc-SGS, CU_Crickets", 1.5, 22, 2.5), -22, cut=350)
bed("insects", cut(NOX + "Cicadas", 0, 12, 1.5), -22, cut=300)
bed("sea", cut(NOX + "Sea_Loop", 0, 27), -18, cut=45)
bed("rain-1", cut(NOX + "Rain_Strong", 0, 16), -17, cut=80)
bed("rain-soft", cut(NOX + "Rain_Calm_Loop", 0, 16), -21, cut=80)
bed("water-1", cut(NOX + "Stream_Calm", 0, 14.8), -18, cut=80)
bed("waterfall", cut(NOX + "Waterfall_Strong", 0, 14), -16, cut=45)
bed("cave", cut(NOX + "Cave_Drips", 0, 27), -23, cut=40, above=(500, 8))
bed("dungeon", cut(NOX + "Cave_Dark", 0, 24), -22, cut=40, above=(400, 6))
bed("tavern", cut("pub-lond", 121, 34, 2.5), -21, cut=90)
bed("city", cut("paseo-colon", 181, 23, 2.5), -20, cut=55)
bed("space", cut("Atmosphere_Drone_Hum", 0, 36, 4), -22, cut=32, quality=0.15)
bunker = load("Scifi_Bunker", mono=False)
bed("machine-room", bunker, -21, cut=35)
bed("fire-1", loop(load(NOX + "Firecamp_Medium"), 9.2, 0.8), -17, cut=70, quality=0.3)
bed("fire-big", loop(load(NOX + "Fire_Big"), 8.8, 0.8), -15, cut=45, quality=0.3)

# A wind that is even enough to stay below everything, from noise that has no seam: gusts come and go in the loop.
dice = Dice(1)


def noise_loop(long, curve):
    n = int(long * RATE)
    f = np.fft.rfftfreq(n, 1 / RATE)
    s = curve(np.maximum(f, 1)) * np.exp(1j * dice.own.uniform(0, TAU, len(f)))
    x = np.fft.irfft(s, n)
    return x / x.std()


def slow(long, turns, low_=0.0):
    """Goes up and down so often in the loop, from low_ to 1."""
    t = np.arange(int(long * RATE)) / (long * RATE)
    x = sum(np.sin(TAU * (k * t + dice.between(0, 1))) * v for k, v in turns)
    return low_ + (1 - low_) * (x - x.min()) / (x.max() - x.min())


def hump(f, hz, wide):
    return np.exp(-0.5 * (np.log2(f / hz) / wide) ** 2)


def gusts(long, sides=2):
    """Two sides that share the gusts but not the noise."""
    big = slow(long, ((2, 1), (3, 0.8), (5, 0.5), (9, 0.2)), 0.25)
    out = []
    for _ in range(sides):
        own = slow(long, ((4, 1), (7, 0.6)), 0.7)
        deep = noise_loop(long, lambda f: hump(f, 190, 1.1) / f**0.3)
        middle = noise_loop(long, lambda f: hump(f, 520, 0.7) / f**0.3)
        thin = noise_loop(long, lambda f: hump(f, 1500, 0.8) / f**0.3)
        out.append(own * (deep * big**0.7 + 0.5 * middle * big**1.5 + 0.16 * thin * big**2.5))
    return np.stack(out, 1)


bed("wind-1", gusts(24), -20, cut=50, quality=0.2)

# ---- Now and then


def chirp(points, dice, breath=0.02):
    """A whistle that goes through these points of seconds and hertz, with a little of its octave."""
    long = points[-1][0]
    t = seconds(long)
    x = sweep(t, points) + 0.12 * sweep(t, [(p, 2 * f) for p, f in points]) + breath * dice.noise(long)[: len(t)]
    return ends(x * np.minimum(1, t / 0.006), 0.003, min(0.02, long / 3))


def song(dice, kind):
    f = dice.near((3600, 4300, 2900, 5200)[kind % 4], 0.08)
    notes, at = [], 0.0
    if kind % 4 == 0:  # Falls three times, the last one longer.
        for k in range(3):
            long = 0.11 + 0.06 * (k == 2)
            notes.append((chirp([(0, f * 1.25), (long * 0.4, f * 1.05), (long, f * 0.8)], dice), -2 * (k == 0), at))
            at += 0.17
    elif kind % 4 == 1:  # A fast trill.
        for k in range(9):
            notes.append((chirp([(0, f * 0.9), (0.02, f * 1.15), (0.045, f * 0.95)], dice), -10 + 1.2 * k if k < 6 else -3, at))
            at += 0.062
    elif kind % 4 == 2:  # Two tones, low and high, as of a tit.
        for k in range(4):
            g = f * (1.32 if k % 2 == 0 else 1.0)
            notes.append((chirp([(0, g), (0.02, g * 1.03), (0.12, g)], dice), 0, at))
            at += 0.17
    else:  # Up, then a flutter.
        notes.append((chirp([(0, f * 0.7), (0.16, f * 1.1)], dice), -1, at))
        at += 0.2
        for k in range(4):
            notes.append((chirp([(0, f * 1.1), (0.03, f * 0.85), (0.05, f)], dice), -3 - k, at))
            at += 0.07
    return mix(*notes)


def far(x, dice, dark=7000, volume=-17, long=0.5):
    """As from between trees."""
    return ends(echo(low(x, dark), long, 4500, volume, dice, 0.03), 0.002, 0.2)


out = [far(norm(song(Dice(10 + i), i)), Dice(20 + i)) for i in range(8)]
put("bird", out, -22, -9)
crows = [ends(echo(bit(p, above=250), 0.5, 3000, -18, Dice(30 + i), 0.04), last=0.2) for i, p in enumerate(("crow_1", "crow_2", "jackdaw"))]
put("crow", crows + [pitch(crows[0], -2), pitch(crows[1], 1.5)], -19, -5)
out = []
for i in range(3):
    dice = Dice(40 + i)
    f = dice.near(390, 0.06)

    def hoot(long, up):
        t = seconds(long)
        line = [(0, f * 0.92), (0.06, f * up), (long * 0.7, f), (long, f * 0.94)]
        x = sweep(t, line) + 0.16 * sweep(t, [(p, 2 * h) for p, h in line]) + 0.1 * sweep(t, [(p, 3 * h) for p, h in line])
        x += 0.12 * norm(moving(dice.noise(long), [(0, f * 1.5), (long, f * 1.2)], 0.6))
        return shape(x, [(0, 0), (0.05, 1), (long * 0.75, 0.8), (long, 0)])

    calls = [(hoot(0.42, 1.02), 0, 0)] + [(hoot(0.17, 1.0), -4, 0.95 + 0.24 * k) for k in range(2)] + [(hoot(0.65, 1.04), -1, 1.45)] if i < 2 else [(hoot(0.5, 1.03), 0, 0), (hoot(0.75, 1.03), 0, 0.8)]
    out.append(far(norm(mix(*calls)), dice, 2500, -13, 0.9))
put("owl", out, -20, -8)
out = []
for i in range(2):
    dice = Dice(50 + i)
    long = (3.1, 2.5)[i]
    t = seconds(long)
    f = (330, 370)[i]
    line = [(0, f * 0.8), (0.35, f * 1.55), (0.7, f * 1.75), (long * 0.7, f * 1.68), (long, f * 1.05)]
    shake = 1 + 0.006 * np.sin(TAU * 5.2 * t) * np.minimum(1, t / 1.2)
    phase = np.cumsum(np.exp(np.interp(t, *(np.array(line).T[0], np.log(np.array(line).T[1])))) * shake) / RATE
    x = sum(v * np.sin(TAU * k * phase) for k, v in ((1, 1), (2, 0.45), (3, 0.2), (4, 0.09), (5, 0.04)))
    x += 0.05 * norm(moving(dice.noise(long), [(0, 900), (long, 700)], 0.8))
    out.append(far(norm(shape(x, [(0, 0), (0.25, 0.7), (0.8, 1), (long * 0.75, 0.7), (long, 0)])), dice, 2600, -11, 1.6))
put("howl", out, -18, -7)

drops = [bit(p, above=300) for p in ("water_drop_medium", "water_drop_synthetic", "ninja/.*WaterDrop")]
out = []
for i in range(5):
    dice = Dice(60 + i)
    t = seconds(0.12)
    f = dice.near(1250, 0.3)
    drop = fall(sweep(t, [(0, f * 0.8), (0.004, f), (0.05, f * 1.9), (0.12, f * 2.1)]), 0.022) * np.minimum(1, t / 0.0008)
    small = fall(sweep(t, [(0, f * 1.6), (0.12, f * 3.2)]), 0.009) * np.minimum(1, t / 0.0008)
    x = mix((norm(drop), 0), (norm(small), -9, dice.near(0.06)), (pitch(drops[i % 2], dice.between(-2, 4))[: int(0.25 * RATE)], -12))
    out.append(ends(echo(x, 0.5, 5000, -17, dice, 0.02), 0.0006, 0.2))
put("drip", out, -22, -8)

out = []
for i in range(3):
    dice = Dice(70 + i)
    long = (5.2, 6.0, 4.6)[i]
    t = seconds(long)
    x = np.zeros(len(t))
    # It rolls: many claps from more and more far away, each duller than the one before.
    for k in range(16):
        at = 0.02 if k == 0 else dice.between(0.05, 1) ** 1.4 * long * 0.6
        size = dice.between(0.35, 1) * np.exp(-at / 1.6)
        clap = dice.noise(1.6) * np.exp(-seconds(1.6) / dice.between(0.12, 0.5)) * np.minimum(1, seconds(1.6) / 0.012)
        clap = low(clap, 1500 / (1 + 2.2 * at) + 90, 2)
        n = int(at * RATE)
        clap = ends(clap[: len(x) - n], 0.001, 0.4)
        x[n : n + len(clap)] += clap * size / clap.std()
    rumble = low(dice.noise(long), 95, 4)
    x = norm(x) + 0.8 * norm(rumble) * np.exp(-t / 1.9) * np.minimum(1, t / 0.2)
    out.append(ends(squeeze(norm(high(x, 26)), 1.6), 0.01, 1.4))
put("thunder", out, -11.5, -2.5, 0.35)

put("creak", [bit("wood_creak_1", 0, 1.1, above=150), bit("wood_creak_2", 0.2, 1.0, above=150), bit("wood_creak_2", 3.3, 4.2, above=150), bit("foley_creak_1", above=150)], -21, -5)
out = []
for i in range(3):
    dice = Dice(80 + i)
    long = 3.2
    x = moving(dice.noise(long), [(0, 260), (1.3, dice.near(720)), (long, 280)], 0.55)
    y = moving(dice.noise(long), [(0, 900), (1.4, dice.near(2100)), (long, 800)], 0.5)
    out.append(ends(shape(mix((norm(x), 0), (norm(y), -13)), [(0, 0), (0.5, 0.35), (1.3, 1), (2.0, 0.5), (long, 0)]), 0.05, 0.5))
put("gust", out, -17, -6)
links = [bit("keys_1", above=300, since=-14), bit("keys_2", above=300, since=-10), bit("keys_jingling", above=300, since=-14)]
put("chain", [ends(echo(mix((pitch(links[i], -15), 0), (pitch(links[(i + 1) % 3], -13), -5, 0.35)), 0.6, 3500, -16, Dice(90 + i), 0.02), last=0.25) for i in range(3)], -20, -6)
pebbles = [bit(p, above=200) for p in ("bricks_drop", "bricks_crunchy", "stone_on_stone")]
put("pebbles", [ends(echo(pitch(x, 5 - i), 0.8, 3500, -14, Dice(95 + i), 0.03), last=0.3) for i, x in enumerate(pebbles)], -21, -6)
t = seconds(5.5)
f = 233.0
church = rings(t, [(f * 0.5, 0.6, 2.4), (f, 1, 1.5), (f * 1.19, 0.7, 1.1), (f * 1.5, 0.45, 0.9), (f * 2.0, 0.8, 0.8), (f * 2.52, 0.3, 0.5), (f * 2.98, 0.35, 0.4), (f * 4.1, 0.25, 0.25), (f * 5.4, 0.14, 0.12)], Dice(100))
put("bell", [ends(echo(ends(norm(low(church, 4200)), 0.0008, 2), 1.2, 2200, -15, Dice(101), 0.05), 0.001, 1.2)], -16, -5)
beeps = []
for i in range(3):
    n = (88, 91, 86)[i]
    hz = 440 * 2 ** ((n - 69) / 12)
    one_ = norm(shape(np.sin(TAU * hz * seconds(0.09)) + 0.2 * np.sin(TAU * 2 * hz * seconds(0.09)), [(0, 0), (0.004, 1), (0.08, 0.8), (0.09, 0)]))
    beeps.append(ends(echo(mix(*[(one_, 0, 0.14 * k) for k in range((2, 1, 3)[i])]), 0.35, 5000, -14, Dice(110 + i), 0.015), 0.001, 0.15))
put("beep", beeps, -23, -9)
steam = [bit("air_burst", above=400), bit("hydraulic_up", 0.15, 0.9, above=400), bit("hydraulic_down", 0.1, 0.9, above=400)]
put("steam", [ends(echo(shape(x, [(0, 1), (len(x) / RATE, 0.2)]), 0.4, 6000, -14, Dice(120 + i), 0.015), 0.004, 0.2) for i, x in enumerate(steam)], -20, -6)

report()
