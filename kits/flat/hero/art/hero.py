"""hero.py PACK OUT [colour ..]: the clips of the hero, as one picture and one sheet for each colour.

PACK is the folder of the New Platformer Pack, OUT the folder for `green.webp` and `green.toml` and the others. It
takes about half a minute. `--strips` writes a strip for each clip instead, to look at.
"""
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
from PIL import Image

import puppet

GROUND = 117.4      # The middle of a foot that stands.
PI2 = 2 * math.pi


def tween(keys, t, around=None):
    """The pose at time `t` between keys `(time, pose)`. With `around` the clip is a circle of that length."""
    names = {name for _, pose in keys for name in pose}
    whole = [(time, {**{n: puppet.REST[n] for n in names}, **pose}) for time, pose in keys]
    if around:
        first, last = whole[0], whole[-1]
        whole = [(last[0] - around, last[1])] + whole + [(first[0] + around, first[1])]
        if len(keys) > 1:
            whole = [(keys[-2][0] - around, whole[-3][1])] + whole + [(keys[1][0] + around, whole[2][1])]
    times = [time for time, _ in whole]
    i = max(0, min(len(times) - 2, int(np.searchsorted(times, t, side='right')) - 1))
    length = times[i + 1] - times[i]
    s = min(1., max(0., (t - times[i]) / length))
    pose = {}
    for name in names:
        at = lambda k: np.asarray(whole[k][1][name], float)

        def slope(k):
            """Towards the next key, but not beyond it: no swing that nobody has asked for."""
            if k == 0 or k == len(times) - 1:
                return np.zeros_like(at(k))
            before = (at(k) - at(k - 1)) / (times[k] - times[k - 1])
            after = (at(k + 1) - at(k)) / (times[k + 1] - times[k])
            both = before * after
            return np.where(both > 0, 2 * both / np.where(both > 0, before + after, 1), 0.)

        a, b, u, v = at(i), at(i + 1), slope(i) * length, slope(i + 1) * length
        value = (2 * s**3 - 3 * s**2 + 1) * a + (s**3 - 2 * s**2 + s) * u + (3 * s**2 - 2 * s**3) * b + (s**3 - s**2) * v
        pose[name] = tuple(value) if value.ndim else float(value)
    return pose


def step(p, x, reach, lift, stand, kick=0.):
    """A foot during a cycle: it goes back with the ground while it stands, and forward through the air."""
    p %= 1
    if p < stand:
        return (x + reach * (1 - 2 * p / stand), GROUND)
    q = (p - stand) / (1 - stand)
    speed = -1.1 * reach / stand * (1 - stand)   # It goes on backwards for a moment, and meets the ground coming back.
    a, b = -reach, reach
    at = (2 * q**3 - 3 * q**2 + 1) * a + (q**3 - 2 * q**2 + q) * speed + (3 * q**2 - 2 * q**3) * b + (q**3 - q**2) * speed
    high = lift * math.sin(math.pi * q**0.8) + kick * math.sin(math.pi * min(1., q * 1.7))
    return (x + at, GROUND - high)


def circle(count):
    return [i / count for i in range(count)]


def idle(p, eyes=1.):
    breath = math.cos(PI2 * p)
    late = math.cos(PI2 * (p - 0.1))
    return {'tall': 1 + 0.016 * breath, 'pivot': 118, 'nod_y': 0.7 * late, 'eyes': eyes,
            'near_hand': (34 - 0.8 * late, 101.2 + 1.5 * late), 'far_hand': (94.5 + 0.8 * late, 99.8 + 1.5 * late)}


def walk(p):
    stand = 0.56
    up = math.cos(2 * PI2 * (p - stand / 2))
    swing = math.cos(PI2 * p)
    return {'y': -2.6 - 1.9 * up, 'turn': 2.5 + 2.4 * math.cos(PI2 * (p + 0.06)), 'tall': 1 + 0.018 * up,
            'nod_x': 1. - 1.2 * math.sin(PI2 * p), 'nod_y': 0.9 * math.cos(2 * PI2 * (p - stand / 2 - 0.12)), 'look_x': 1.5,
            'near_foot': step(p, 57, 16, 7.5, stand), 'far_foot': step(p + 0.5, 70, 16, 7.5, stand),
            'near_hip': 54, 'far_hip': 73, 'near_knee': -2, 'far_knee': -2,
            'near_hand': (34 - 6.5 * swing, 98 - 4 * swing), 'far_hand': (95 + 6 * swing, 97 - 4.5 * swing)}


def run(p):
    stand = 0.36
    down = math.cos(2 * PI2 * (p - stand / 2))
    swing = math.cos(PI2 * (p - 0.02))
    return {'x': 2, 'y': -5.6 + 4.6 * down, 'turn': 10 + 2 * math.sin(2 * PI2 * p) + 1.5 * math.cos(PI2 * p),
            'tall': 1 - 0.045 * math.cos(2 * PI2 * (p - stand / 2 - 0.02)), 'pivot': 114,
            'nod_x': 1.5, 'nod_y': 1.7 * math.cos(2 * PI2 * (p - stand / 2 - 0.06)), 'look_x': 2.5,
            'near_foot': step(p, 58, 23, 9, stand, 8), 'far_foot': step(p + 0.5, 68, 23, 9, stand, 8),
            'near_hip': 55, 'far_hip': 73, 'near_knee': -5, 'far_knee': -5,
            'near_hand': (33 - 9 * swing, 96 - 9 * swing), 'far_hand': (94 + 9 * swing, 94 - 9 * swing),
            'near_elbow': 5, 'far_elbow': -5}


def crawl(p):
    stand = 0.56
    sway = math.cos(PI2 * p)
    return {**LOW, 'y': LOW['y'] - 0.8 + 0.8 * math.cos(2 * PI2 * (p - 0.28)), 'turn': 5 + 2.5 * sway, 'look_x': 2,
            'near_foot': step(p, 48, 12, 5, stand), 'far_foot': step(p + 0.5, 80, 12, 5, stand),
            'near_hand': (28 - 3 * sway, 98 - 3 * sway), 'far_hand': (100 + 3 * sway, 97 - 3 * sway)}


def climb(p):
    """From behind. Hands and feet hold on while the body goes up, so they sink as evenly as it climbs."""
    def hold(p, high, low, part=0.62):
        p %= 1
        if p < part:
            return high + (low - high) * p / part, 0.
        q = (p - part) / (1 - part)
        return low + (high - low) * (q * q * (3 - 2 * q)), math.sin(math.pi * q)

    left, left_off = hold(p, 58, 88)
    right, right_off = hold(p + 0.5, 58, 88)
    near, near_off = hold(p + 0.5, 106, 118)
    far, far_off = hold(p, 106, 118)
    sway = math.sin(PI2 * (p + 0.05))
    return {'turn': 4 * sway, 'x': 1.5 * sway, 'y': -2 - 1.2 * math.cos(2 * PI2 * p), 'nod_x': -2 * sway, 'pivot': 90,
            'near_hand': (22 - 3 * left_off, left), 'far_hand': (106 + 3 * right_off, right),
            'near_elbow': 7, 'far_elbow': -7,
            'near_foot': (50 - 2 * near_off, near), 'far_foot': (78 + 2 * far_off, far), 'near_knee': 5, 'far_knee': -5}


def swim(p):
    """One stroke: both arms reach forward, pull back, and the body shoots ahead."""
    keys = [
        (0.00, {'near_hand': (28, 60), 'far_hand': (98, 58), 'tall': 1.05, 'near_foot': (54, 123), 'far_foot': (72, 124)}),
        (0.30, {'near_hand': (18, 84), 'far_hand': (109, 82), 'tall': 0.97, 'near_foot': (46, 116), 'far_foot': (82, 117)}),
        (0.52, {'near_hand': (30, 106), 'far_hand': (98, 105), 'tall': 0.95, 'near_foot': (42, 111), 'far_foot': (86, 111)}),
        (0.72, {'near_hand': (38, 96), 'far_hand': (90, 95), 'tall': 1.02, 'near_foot': (52, 122), 'far_foot': (74, 123)}),
    ]
    pose = tween(keys, p, 1.)
    wave = math.sin(PI2 * p)
    return {**pose, 'turn': 52 + 5 * wave, 'face': -30, 'pivot': 84, 'x': 2, 'y': 1.5 * math.cos(PI2 * (p - 0.1)), 'loose': 1.,
            'look_x': 1.5, 'look_y': -1.5, 'nod_x': 1.2 * wave, 'near_hip': 54, 'far_hip': 74, 'near_elbow': 6, 'far_elbow': -6}


def push(p):
    stand = 0.6
    strain = math.cos(2 * PI2 * (p - stand / 2))
    return {'x': -3 + 1. * strain, 'y': -1.6 + 1.2 * strain, 'turn': 13 + 1.5 * strain, 'tall': 0.97 - 0.015 * strain,
            'look_x': 2.5, 'nod_x': 2, 'eyes': 0.62, 'near_foot': step(p, 47, 13, 6, stand), 'far_foot': step(p + 0.5, 62, 13, 6, stand),
            'near_hip': 53, 'far_hip': 71, 'near_knee': -3, 'far_knee': -3,
            'near_hand': (97, 98), 'far_hand': (98, 80), 'near_elbow': 0, 'far_elbow': -2}


def wall(p):
    wave = math.sin(PI2 * p)
    return {'x': -7, 'y': -4, 'turn': -5 + wave, 'look_x': -3.5, 'look_y': 1.5, 'nod_x': -1.5, 'nod_y': -1.6 + 0.6 * wave,
            'far_hand': (105, 74), 'far_elbow': 4, 'far_foot': (91, 110.5), 'far_knee': 5, 'far_hip': 75,
            'near_foot': (52 + wave, 114.5 - wave), 'near_knee': 3, 'near_hand': (26, 83 + 2.2 * wave), 'near_elbow': 6}


def fall(p):
    wave = math.sin(PI2 * p)
    side = math.cos(PI2 * p)
    return {'y': -8, 'tall': 1.025 + 0.01 * wave, 'turn': -2 + 1. * side, 'look_x': 1, 'look_y': 2.2, 'nod_y': -2.4,
            'near_hand': (26 + side, 77 + 3.4 * wave), 'far_hand': (102 + side, 75 - 3.4 * wave), 'near_elbow': 7, 'far_elbow': -7,
            'near_foot': (49 + 2 * wave, 112 - 1.6 * side), 'far_foot': (79 + 2 * wave, 110 + 1.6 * side),
            'near_knee': 3, 'far_knee': -3}


LOW = {'pivot': 118, 'tall': 0.93, 'y': 8., 'near_foot': (39.5, GROUND), 'far_foot': (88.5, GROUND),
       'near_hand': (28, 100), 'far_hand': (100, 98), 'near_hip': 47, 'far_hip': 81}
FREE = {'near_hand': (28, 82), 'far_hand': (101, 79), 'near_elbow': 7, 'far_elbow': -7}
TOP = {'y': -8, 'tall': 1.0, 'near_foot': (47, 110.5), 'far_foot': (80, 107), 'look_x': 1.5, 'near_knee': 3, 'far_knee': -3, **FREE}


def keyed(*keys, **more):
    """One pose for each frame, as `(pose, more)`, or numbers of frames between."""
    return [(pose, more) for pose in keys]


def between(keys, times):
    return [tween(keys, t) for t in times]


def die(t):
    lie = {'turn': -90, 'pivot': 112, 'x': 22, 'y': -23, 'loose': 1., 'near_foot': (52, 121), 'far_foot': (77, 119),
           'near_hand': (37, 106), 'far_hand': (99, 96), 'nod_y': 0}
    keys = [
        (0, {'turn': -9, 'x': -2, 'tall': 0.9, 'near_hand': (26, 92), 'far_hand': (103, 90), 'nod_y': 3, 'eyes': 1.1}),
        (2, {'turn': -30, 'x': 0, 'y': -17, 'tall': 1.05, 'near_hand': (22, 78), 'far_hand': (107, 74), 'loose': 0.6,
             'near_foot': (50, 116), 'far_foot': (80, 114), 'nod_x': 3}),
        (4, {'turn': -66, 'x': 12, 'y': -24, 'near_hand': (22, 80), 'far_hand': (107, 80), 'loose': 1.,
             'near_foot': (48, 119), 'far_foot': (82, 115)}),
        (5.6, {**lie, 'tall': 0.93, 'nod_y': -3}),
        (7, {**lie, 'turn': -84, 'y': -28.5, 'near_foot': (50, 118), 'far_foot': (78, 115), 'near_hand': (31, 98), 'far_hand': (104, 88)}),
        (8.6, {**lie, 'tall': 0.97, 'nod_y': -1.5}),
        (10, lie),
        (11, {**lie, 'far_hand': (98, 98)}),
    ]
    return {**tween(keys, t), 'eyes': 1.1 if t < 2 else 0.}


def cheer(t):
    high = {'near_hand': (21, 64), 'far_hand': (107, 62), 'near_elbow': 9, 'far_elbow': -9}
    keys = [
        (0, {'pivot': 118, 'tall': 0.84, 'near_hand': (26, 98), 'far_hand': (102, 97), 'nod_y': 3, 'near_foot': (42, GROUND), 'far_foot': (83, GROUND)}),
        (2, {'pivot': 118, 'tall': 1.07, 'y': -12, **high, 'near_foot': (50, 113), 'far_foot': (74, 113), 'turn': -2}),
        (4, {'pivot': 118, 'tall': 1.01, 'y': -18, **high, 'nod_y': -2, 'near_foot': (45, 105), 'far_foot': (81, 103), 'turn': -4}),
        (6, {'pivot': 118, 'tall': 1.04, 'y': -9, 'near_hand': (23, 70), 'far_hand': (105, 68), 'near_elbow': 8, 'far_elbow': -8, 'near_foot': (46, 113), 'far_foot': (79, 113), 'turn': -1}),
        (7.4, {'pivot': 118, 'tall': 0.9, 'y': 0, 'near_hand': (25, 84), 'far_hand': (103, 82), 'nod_y': 2, 'near_foot': (43, GROUND), 'far_foot': (82, GROUND)}),
    ]
    return {**tween(keys, t, 10), 'eyes': -1}


def flip(p):
    way = p * p * (3 - 2 * p) * 0.4 + p * 0.6
    tuck = math.sin(math.pi * p)
    return {'turn': 360 * way, 'pivot': 84, 'y': -8 + 4 * tuck, 'tall': 1 - 0.05 * tuck, 'loose': 1.,
            'near_foot': (47 + 6 * tuck, 118 - 5 * tuck), 'far_foot': (80 - 5 * tuck, 115 - 3 * tuck),
            'near_hand': (28 + 4 * tuck, 84 + 20 * tuck), 'far_hand': (101 - 4 * tuck, 81 + 21 * tuck), 'look_x': 1.5}


def clips():
    """Name, pictures of it as `(pose, more)`, and what stands in the sheet."""
    out = {}

    def add(name, poses, about, **more):
        out[name] = ([(pose, more) for pose in poses], about)

    # Twice without and once with a blink.
    out['idle'] = ([(idle(p), {}) for p in circle(10)] + [(idle(0.4, 0.4), {}), (idle(0.5, 0.), {}), (idle(0.6, 0.5), {})],
                   'fps = 8')
    add('walk', map(walk, circle(12)), 'fps = 18, events = { 0 = "footstep", 6 = "footstep" }')
    add('run', map(run, circle(12)), 'fps = 28, events = { 0 = "footstep", 6 = "footstep" }')
    add('skid', between([
        (0, {'turn': -2, 'near_foot': (56, 117), 'far_foot': (84, 115), 'look_x': 2}),
        (1, {'turn': -15, 'x': -3, 'y': -1, 'tall': 0.95, 'near_foot': (60, GROUND), 'far_foot': (93, 116), 'nod_x': 4, 'look_x': 2,
             'near_hand': (24, 88), 'far_hand': (105, 84), 'near_elbow': 6, 'far_elbow': -5, 'near_hip': 54, 'far_hip': 76, 'far_knee': 3}),
        (3, {'turn': -12, 'x': -2, 'tall': 0.96, 'near_foot': (59, GROUND), 'far_foot': (92, 116.4), 'nod_x': 2.5, 'look_x': 2,
             'near_hand': (25, 91), 'far_hand': (104, 88), 'near_elbow': 6, 'far_elbow': -5, 'near_hip': 54, 'far_hip': 76, 'far_knee': 3}),
    ], (0.7, 1, 2, 3)), 'fps = 20, mode = "once"', mouth='open')
    add('jump', between([
        (0, {'y': -5, 'tall': 1.13, 'turn': 4, 'near_foot': (50, GROUND), 'far_foot': (72, 116), 'near_hip': 54, 'far_hip': 73,
             'near_hand': (31, 109), 'far_hand': (97, 107), 'nod_y': 3.5, 'look_x': 1.5, 'look_y': -1.5}),
        (2, {'y': -9, 'tall': 1.08, 'turn': 4, 'near_foot': (47, 114.5), 'far_foot': (77, 108), 'near_hip': 53, 'far_hip': 75,
             'near_hand': (27, 90), 'far_hand': (102, 86), 'near_elbow': 6, 'far_elbow': -6, 'nod_y': 1.5, 'look_x': 1.5, 'look_y': -1.5}),
        (4, {**TOP, 'turn': 2, 'tall': 1.03, 'near_hand': (27, 78), 'far_hand': (102, 75), 'far_foot': (81, 105), 'nod_y': -1}),
        (6, {**TOP, 'nod_y': -2}),
    ], range(7)), 'fps = 20, mode = "once"')
    add('fall', map(fall, circle(6)), 'fps = 14', mouth='open')
    wide = {'near_foot': (40, GROUND), 'far_foot': (87, GROUND), 'near_hip': 48, 'far_hip': 80}
    add('land', between([
        (0, {**wide, 'pivot': 118, 'tall': 0.78, 'near_hand': (22, 88), 'far_hand': (108, 86), 'near_elbow': 6, 'far_elbow': -6, 'nod_y': 5, 'eyes': 0.55}),
        (1, {**wide, 'pivot': 118, 'tall': 0.84, 'near_hand': (24, 97), 'far_hand': (106, 95), 'nod_y': 3.5, 'eyes': 0.65}),
        (3, {'pivot': 118, 'tall': 1.045, 'y': -0.5, 'near_hand': (33, 106), 'far_hand': (96, 105), 'nod_y': -2}),
        (5, {'pivot': 118, 'tall': 0.99}),
        (6, {'pivot': 118}),
    ], range(6)), 'fps = 26, mode = "once"')
    add('flip', map(flip, circle(9)), 'fps = 24, mode = "once"')
    add('crouch', between([(0, {'pivot': 118}), (2, {**LOW, 'tall': 0.86, 'nod_y': 2.5}), (4, LOW)], (1, 2, 3, 4)), 'fps = 24, mode = "once"')
    add('crawl', map(crawl, circle(8)), 'fps = 13')
    add('climb', map(climb, circle(8)), 'fps = 12, events = { 0 = "footstep", 4 = "footstep" }', back=True)
    add('wall', map(wall, circle(4)), 'fps = 9')
    add('dash', between([
        (0, {'turn': 14, 'x': -4, 'tall': 0.9, 'y': -3, 'near_foot': (46, 116), 'far_foot': (66, 117), 'near_hand': (24, 95), 'far_hand': (96, 104), 'eyes': 0.6}),
        (1, {'turn': 40, 'x': 6, 'tall': 1.12, 'y': -13, 'near_foot': (29, 113), 'far_foot': (42, 118), 'near_hip': 55, 'far_hip': 72,
             'near_hand': (28, 110), 'far_hand': (94, 112), 'nod_y': 3.5, 'eyes': 0.6, 'look_x': 1, 'face': -20}),
        (3, {'turn': 34, 'x': 5, 'face': -18, 'tall': 1.08, 'y': -11, 'near_foot': (31, 111), 'far_foot': (45, 116), 'near_hip': 55, 'far_hip': 72,
             'near_hand': (28, 108), 'far_hand': (94, 110), 'nod_y': 2, 'eyes': 0.7, 'look_x': 1}),
    ], (0, 1, 2, 3)), 'fps = 24, mode = "once"')
    add('swim', map(swim, circle(10)), 'fps = 11')
    add('push', map(push, circle(8)), 'fps = 12, events = { 0 = "footstep", 4 = "footstep" }')
    add('hurt', between([
        (0, {'turn': -10, 'x': -2, 'tall': 0.9, 'near_hand': (24, 86), 'far_hand': (106, 82), 'nod_x': 4, 'near_elbow': 6, 'far_elbow': -6}),
        (1, {'turn': -20, 'x': -4, 'y': -7, 'tall': 1.04, 'near_hand': (22, 76), 'far_hand': (108, 72), 'nod_x': 3, 'near_elbow': 6, 'far_elbow': -6,
             'near_foot': (56, 114), 'far_foot': (87, 110)}),
        (3, {'turn': -14, 'x': -3, 'y': -4, 'near_hand': (24, 84), 'far_hand': (105, 80), 'nod_x': -1, 'near_elbow': 6, 'far_elbow': -6,
             'near_foot': (54, 116), 'far_foot': (84, 113)}),
        (5, {'turn': -4, 'x': -1, 'near_foot': (47, GROUND), 'far_foot': (80, GROUND), 'near_hand': (31, 96), 'far_hand': (98, 95)}),
    ], (0, 1, 2, 3, 4)), 'fps = 16, mode = "once"', mouth='sad')
    out['hurt'] = ([({**pose, 'eyes': 0. if i < 4 else 0.6}, more) for i, (pose, more) in enumerate(out['hurt'][0])], out['hurt'][1])
    add('die', map(die, range(12)), 'fps = 18, mode = "once"', mouth='sad')
    add('cheer', map(cheer, range(10)), 'fps = 16, events = { 7 = "footstep" }', mouth='grin')
    lunge = {'near_foot': (40, GROUND), 'far_foot': (95, GROUND), 'near_hip': 54, 'far_hip': 77, 'look_x': 2.5}
    strike = between([
        (0, {'turn': -7, 'x': -2, 'tall': 0.97, 'far_hand': (92, 96), 'near_hand': (31, 95), 'look_x': 2}),
        (1.6, {'turn': -17, 'x': -8, 'tall': 0.93, 'far_hand': (86, 94), 'near_hand': (25, 84), 'far_foot': (84, 115.5), 'near_foot': (43, GROUND), 'look_x': 2.5, 'nod_x': -1.5, 'fist': 1.1}),
        (3, {**lunge, 'turn': 13, 'x': 9, 'tall': 1.05, 'far_hand': (119, 87), 'near_hand': (27, 106), 'far_elbow': 0, 'nod_x': 3, 'fist': 1.45}),
        (4, {**lunge, 'turn': 14, 'x': 10, 'tall': 1.01, 'far_hand': (118, 88), 'near_hand': (24, 99), 'far_elbow': 0, 'nod_x': 1, 'fist': 1.35}),
        (6, {'turn': 6, 'x': 4, 'far_hand': (102, 96), 'near_hand': (30, 98), 'far_foot': (89, GROUND), 'near_foot': (42, GROUND), 'look_x': 1.5}),
        (8, {}),
    ], range(8))
    out['strike'] = ([({**pose, 'eyes': 0.65 if i < 6 else 1.}, {'mouth': 'open' if 3 <= i < 5 else 'smile'})
                      for i, pose in enumerate(strike)],
                     'fps = 24, mode = "once", events = { 2 = "swing", 3 = "hit", 5 = "cancel" }')
    throw = between([
        (0, {'turn': -6, 'x': -2, 'far_hand': (103, 82), 'far_elbow': -5, 'near_hand': (32, 98), 'look_x': 2}),
        (2, {'turn': -18, 'x': -7, 'tall': 1.02, 'far_hand': (105, 50), 'far_elbow': 6, 'near_hand': (28, 86), 'far_foot': (87, 113), 'near_foot': (46, GROUND), 'look_x': 2, 'nod_x': -2, 'fist': 1.15}),
        (3.3, {**lunge, 'turn': 8, 'x': 5, 'tall': 1.03, 'far_hand': (117, 66), 'far_elbow': -6, 'near_hand': (24, 98), 'nod_x': 3, 'fist': 1.2}),
        (4.4, {**lunge, 'turn': 15, 'x': 8, 'tall': 0.97, 'far_hand': (112, 97), 'far_elbow': -4, 'near_hand': (22, 92), 'near_foot': (40, 114.5), 'nod_x': 2}),
        (6, {'turn': 6, 'x': 3, 'far_hand': (98, 104), 'near_hand': (30, 99), 'far_foot': (88, GROUND), 'near_foot': (43, GROUND), 'look_x': 1.5}),
        (8, {}),
    ], range(8))
    out['throw'] = ([(pose, {'mouth': 'open' if 3 <= i < 5 else 'smile'}) for i, pose in enumerate(throw)],
                    'fps = 24, mode = "once", events = { 3 = "release", 5 = "cancel" }')
    # Away from whoever looks, such as into a door.
    add('leave', [{**walk(p), 'turn': 3 * math.cos(PI2 * p), 'look_x': 0, 'nod_x': 0,
                   'near_foot': (52, step(p, 0, 1, 9, 0.5)[1] - 1), 'far_foot': (76, step(p + 0.5, 0, 1, 9, 0.5)[1] - 1),
                   'near_knee': 0, 'far_knee': 0} for p in circle(8)], 'fps = 13, events = { 0 = "footstep", 4 = "footstep" }', back=True)
    return out


def strips(source, out, colour):
    hero = puppet.Puppet(source + '/Vector/Characters', colour)
    for name, (frames, _) in clips().items():
        pictures = [hero.draw(pose, **more) for pose, more in frames]
        w, h = pictures[0].size
        strip = Image.new('RGBA', (w * len(pictures), h))
        for i, picture in enumerate(pictures):
            strip.paste(picture, (i * w, 0))
        strip.save(f'{out}/{colour}_{name}.png')


HEAD = """# {colour}: made by art/hero.py. One unit is one tile of 128 pixels, and the hero looks to the right.
# Feet stay where they are on the ground when `walk` moves {walk:.1f} units in a second and `run` {run:.1f}: for another speed set
# `sprite_animation.speed` to the speed divided by that. The frames are cut out, so each has its own pivot: the ground.
pixels_per_unit = 128
filter = "smooth"

"""


def ranges(numbers):
    """`0-5, 8`, as a sheet writes it."""
    parts = []
    for n in numbers:
        if parts and parts[-1][1] == n - 1:
            parts[-1][1] = n
        else:
            parts.append([n, n])
    return ', '.join(str(a) if a == b else f'{a}-{b}' for a, b in parts)


def pack(source, out, colour, wide=2048, gap=2):
    hero = puppet.Puppet(source + '/Vector/Characters', colour)
    pictures, places, lines = [], [], []
    for name, (frames, about) in clips().items():
        first = len(pictures)
        for pose, more in frames:
            picture = hero.draw(pose, **more)
            box = picture.getchannel('A').point(lambda v: 255 if v > 2 else 0).getbbox()
            pictures.append(picture.crop(box))
            places.append(box)
        numbers = list(range(first, len(pictures)))
        if name == 'idle':
            calm = numbers[:10]
            numbers = calm + calm + calm[:4] + numbers[10:] + calm[7:]
        lines.append(f'clips.{name} = {{ frames = "{ranges(numbers)}", {about} }}')
    order = sorted(range(len(pictures)), key=lambda i: (-pictures[i].height, i))
    x = y = high = 0
    at = {}
    for i in order:
        w, h = pictures[i].size
        if x + w > wide:
            x, y, high = 0, y + high + gap, 0
        at[i] = (x, y)
        x, high = x + w + gap, max(high, h)
    whole = Image.new('RGBA', (wide, y + high), puppet.LINE + (0,))
    for i, place in at.items():
        whole.paste(pictures[i], place)
    # Nothing can be seen where alpha is 0, and one colour there is small.
    whole.save(f'{out}/{colour}.webp', quality=74, method=6, alpha_quality=80, exact=True)
    unit = puppet.FINE // puppet.DOWN
    frames, pivots = [], []
    for i, picture in enumerate(pictures):
        w, h = picture.size
        # The middle of the drawing, and the ground, one unit inside the outer line of the feet.
        px, py = (64 - puppet.LEFT) * unit - places[i][0], (126.5 - puppet.TOP) * unit - places[i][1]
        frames.append(f'f{i:03} = [{at[i][0]}, {at[i][1]}, {w}, {h}]')
        pivots.append(f'f{i:03} = [{px / w:.4f}, {1 - py / h:.4f}]')
    # During `stand` of a cycle a foot goes twice its reach.
    speeds = {'walk': 2 * 16 / 0.56 / 12 * 18 / 64, 'run': 2 * 23 / 0.36 / 12 * 28 / 64}
    with open(f'{out}/{colour}.toml', 'w') as file:
        file.write(HEAD.format(colour=f'The {colour} hero', **speeds) + '\n'.join(lines))
        file.write('\n\n[frames]\n' + '\n'.join(frames) + '\n\n[pivots]\n' + '\n'.join(pivots) + '\n')


if __name__ == '__main__':
    words = [w for w in sys.argv[1:] if not w.startswith('--')]
    source, out, colours = words[0], words[1], words[2:] or ['green', 'pink', 'purple', 'yellow', 'beige']
    os.makedirs(out, exist_ok=True)
    for colour in colours:
        if '--strips' in sys.argv:
            strips(source, out, colour)
        else:
            pack(source, out, colour)
