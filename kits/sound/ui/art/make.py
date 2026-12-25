"""Sounds of menus, dialogues and rewards. One family: soft wooden and glass tones of one scale, so that any two fit."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "steps", "art"))
from sounds import *

PIECE = "sound/ui"
FOLDER = "sounds/ui/"


def put(name, sounds, level, peak=-4.0, quality=0.4):
    takes(PIECE, FOLDER + name, sounds, level, peak, quality)


def hertz(note):
    return 440 * 2 ** ((note - 69) / 12)


def wood(note, long=0.06, bright=1.0):
    """A small bar of wood, as of a marimba: the fourth and the tenth partial, gone much sooner than the tone."""
    f = hertz(note)
    t = seconds(long * 6)
    parts_of_it = [(f, 1, long), (f * 3.93, 0.35 * bright, long * 0.25), (f * 9.6, 0.16 * bright, long * 0.09)]
    knock = Dice(int(note)).noise(0.006) * np.exp(-seconds(0.006) / 0.0011)
    return mix(rings(t, [p for p in parts_of_it if p[0] < 14000]), (low(knock, 5000), -9 + 4 * (bright - 1)))


def glass(note, long=0.25, bright=1.0):
    """A small bell."""
    f = hertz(note)
    parts_of_it = [(f, 1, long), (f * 2.0, 0.35 * bright, long * 0.55), (f * 3.01, 0.2 * bright, long * 0.35), (f * 5.43, 0.1 * bright, long * 0.12)]
    return rings(seconds(long * 5), [p for p in parts_of_it if p[0] < 15000])


def tune(tones, gap):
    """Tones one after the other: each a sound, or one with its volume."""
    return mix(*((t[0], t[1], gap * i) if isinstance(t, tuple) else (t, 0, gap * i) for i, t in enumerate(tones)))


def air(long, a, b, seed=1):
    x = moving(Dice(seed).noise(long), [(0, a), (long, b)], 0.45)
    return norm(shape(x, [(0, 0), (long * 0.35, 1), (long, 0)]))


# Every tone is of C major without the fourth and the seventh, so that nothing rubs against anything else.
real = [bit(p, above=300) for p in (r"UI/click_double_on\.", "finger_click", "light_switch_on")]
put("click", [ends(mix((wood(n, 0.035, 1.3), 0), (real[i % 3][: int(0.03 * RATE)], -9)), 0.0005, 0.02) for i, n in enumerate((72, 74, 71))], -18.5)
put("blip", [ends(wood(n, 0.028, 0.8), 0.0005, 0.02) for n in (79,)], -20)
put("tick", [ends(mix((wood(91, 0.008, 1.4), 0), (real[2][: int(0.01 * RATE)], -10)), 0.0004, 0.01)], -24)
put("tab", [ends(tune([wood(76, 0.03), wood(79, 0.035)], 0.035), 0.0005, 0.02)], -19)
put("back", [ends(tune([wood(76, 0.04), wood(69, 0.055)], 0.055), 0.0005, 0.03)], -18.5)
put("confirm", [ends(tune([mix(wood(n, 0.06), (glass(n + 12, 0.1), -14)) for n in (72, 79, 84)], 0.055), 0.0005, 0.05)], -16)
buzz = [low(squeeze(norm(sweep(seconds(0.13), [(0, hertz(n)), (0.13, hertz(n) * 0.97)], "saw")), 1.5), 1400) for n in (48, 48)]
put("error", [ends(mix((norm(shape(buzz[0], [(0, 0), (0.006, 1), (0.08, 0.7), (0.13, 0)])), 0), (norm(shape(buzz[1], [(0, 0), (0.006, 1), (0.08, 0.7), (0.13, 0)])), 0, 0.15), (wood(48, 0.05), -2), (wood(48, 0.05), -2, 0.15)), 0.001, 0.03)], -16.5)
put("refuse", [ends(tune([wood(55, 0.04, 0.6), wood(54, 0.05, 0.6)], 0.07), 0.0005, 0.03)], -18.5)
put("open", [ends(mix((air(0.2, 700, 2600), -5), (wood(67, 0.04), -4), (wood(74, 0.05), -3, 0.06)), 0.001, 0.05)], -19)
put("close", [ends(mix((air(0.18, 2400, 600), -5), (wood(74, 0.035), -4), (wood(67, 0.05), -3, 0.055)), 0.001, 0.05)], -19)
put("toggle-on", [ends(tune([wood(72, 0.02, 1.3), wood(79, 0.03, 1.3)], 0.045), 0.0005, 0.02)], -19)
put("toggle-off", [ends(tune([wood(79, 0.02, 1.3), wood(72, 0.03, 1.3)], 0.045), 0.0005, 0.02)], -19)
paper = [bit("page_turn", above=300, since=-16)[: int(0.12 * RATE)], bit("paper_move", above=300, since=-16)[: int(0.12 * RATE)]]
put("select", [ends(mix((wood(n, 0.03), 0), (paper[i % 2], -10)), 0.0005, 0.03) for i, n in enumerate((67, 69))], -19.5)

# Letters of a text that appears, for a low, a middle and a high voice.
for name, notes in (("letter", (69, 72, 70, 67, 71)), ("letter-low", (54, 57, 55, 52, 56)), ("letter-high", (81, 84, 82, 79, 83))):
    out = []
    for n in notes:
        t = seconds(0.055)
        f = hertz(n)
        voice = 0.8 * np.sin(TAU * f * t) + 0.35 * np.sin(TAU * 2 * f * t) + 0.18 * np.sin(TAU * 3 * f * t)
        out.append(ends(shape(voice, [(0, 0), (0.004, 1), (0.02, 0.8), (0.055, 0)]), 0.002, 0.02))
    put(name, out, -23, -8)

put("notice", [ends(tune([glass(79, 0.22, 0.8), glass(84, 0.3, 0.8)], 0.11), 0.0008, 0.2)], -16)
put("message", [ends(mix(wood(84, 0.05), (glass(91, 0.12), -8, 0.01)), 0.0005, 0.08)], -18)
put("warning", [ends(tune([mix(wood(64, 0.07), (glass(76, 0.1), -10)), mix(wood(60, 0.09), (glass(72, 0.12), -10))] * 2, 0.16), 0.0005, 0.08)], -15)
put("count", [ends(mix(wood(n, 0.03, 1.2), (glass(n + 12, 0.05), -12)), 0.0005, 0.03) for n in (84, 86, 88)], -20)
put("buy", [ends(tune([glass(88, 0.08), glass(95, 0.2)], 0.05), 0.0005, 0.12)], -15.5)
put("star", [ends(mix((glass(n, 0.3), 0), (glass(n + 7, 0.25), -4, 0.045), (glass(n + 12, 0.3), -5, 0.09), (air(0.35, 2500, 7000, n), -20)), 0.0008, 0.25) for n in (79, 81, 84)], -14.5)
put("level-up", [ends(mix((tune([mix(wood(n, 0.09), (glass(n + 12, 0.22), -7)) for n in (72, 76, 79, 84)], 0.085), 0), *[(glass(n, 0.5, 0.6), -7, 0.36) for n in (84, 88, 91)]), 0.0005, 0.4)], -11.5)
put("secret", [ends(tune([glass(n, 0.22, 0.7) for n in (79, 78, 75, 69, 68, 76, 80, 84)], 0.105), 0.0005, 0.3)], -13)
put("countdown", [ends(mix(wood(67, 0.1), (glass(67, 0.12), -5)), 0.0005, 0.08)], -14)
put("go", [ends(mix(wood(79, 0.15), (glass(79, 0.4), -3), (glass(84, 0.4), -6)), 0.0005, 0.25)], -11)

# Played on real instruments.
for name, file, level in (("win", "vibraphone_level_complete", -10.5), ("win-big", "brass_level_complete", -9.5), ("lose", "vibraphone_defeated", -12), ("lose-big", "brass_defeated", -11), ("start", "vibraphone_level_start", -12), ("mystery", "vibraphone_mystery", -13), ("shock", "horror_sting", -9.5)):
    put(name, [trim(high(load(file), 60), -30, -50, 0.002, 0.25)], level, -2.5)

report()
