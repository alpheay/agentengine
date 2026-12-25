"""Enemies that live: `python3 enemies.py PACK OUT [name ..]`. The pack has two pictures of a step for each. Here the
shapes of one drawing are squashed, stretched, turned and carried along, and the outer line is drawn anew around them,
so that it stays as thick in every frame. All of them look to the right.
"""
import math
import os
import sys

import numpy as np
from PIL import Image, ImageOps

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from shapes import TAU, carried, centre, line, outlined, pack, picture, polygon, read, shifted, turned, with_points  # noqa

BOX = (-20, -28, 104, 116)      # In units of the drawings, whose ground is at 64.
GROUND = 63.25
LOOP = 'fps = {}, mode = "loop"'
ONCE = 'fps = {}, mode = "once"'


def wave(t, late=0.):
    return math.sin(TAU * (t - late))


def cycle(count):
    return [i / count for i in range(count)]


def blob(sy, lean=0., base=60., x=32., sx=None):
    """Squashed to `sy` of its height, as wide as it then has to be, with its top `lean` to the front."""
    sx = 1 + (1 - sy) * .62 if sx is None else sx

    def move(p):
        up = base - p[:, 1]
        out = p.copy()
        out[:, 0] = x + (p[:, 0] - x) * sx - lean * (up / 34).clip(0)
        out[:, 1] = base - up * sy
        return out
    return move


def puff(t, middle):
    """A cloud that goes apart, from 0 to 1."""
    shapes = []
    for i in range(7):
        a = TAU * i / 7 + .4
        far = 8 + 20 * t ** .6
        r = (11 if i % 2 else 8.5) * (1 - t) ** .7
        cx, cy = 32 + math.cos(a) * far * 1.1, middle + math.sin(a) * far * .8
        if r > .8:
            shapes.append(polygon([(cx + math.cos(TAU * k / 24) * r, cy + math.sin(TAU * k / 24) * r) for k in range(24)],
                                  (0xF4, 0xF6, 0xF8)))
    return shapes


def drawn(shapes, thin=4.):
    if not shapes:
        return Image.new('RGBA', (BOX[2] * 2, BOX[3] * 2))
    return ImageOps.mirror(picture(outlined(shapes, thin), BOX))


def ground_cut(image):
    """What stands on the ground ends there."""
    out = Image.new('RGBA', image.size, (0x35, 0x35, 0x41, 0))
    high = round((64 - BOX[1]) * 2)
    out.paste(image.crop((0, 0, image.width, high)), (0, 0))
    return out


class Drawings:
    def __init__(self, source):
        self.source = source

    def __call__(self, name, *numbers):
        shapes = read(f'{self.source}/Vector/Enemies/{name}.svg')
        return [shapes[i] for i in numbers] if numbers else shapes[1:]


def ending(squashed, middle=44):
    """The last frames of `die`: from flat to a cloud, and then nothing."""
    return squashed + [puff(t, middle) for t in (.02, .12, .28, .46, .66, .84)] + [[]]


def slime(d, kind='normal', spike=0):
    walk = d(f'slime_{kind}_walk_a')
    body, eye = walk[:spike + 3], walk[spike + 3:]
    shut = [s for s in d(f'slime_{kind}_rest')[spike + 3:]]
    flat = d(f'slime_{kind}_flat')
    small = spike

    def pose(sy, lean=0., eyes=True, look=0.):
        move = blob(sy, lean)
        out = []
        for i, shape in enumerate(body):
            if i < small:       # The spike sits on top.
                out.append(with_points(shape, lambda p: p + (move(p[:1] * 0 + (32, 27)) - (32, 27))))
            elif i == small + 2:        # The shine.
                out.append(carried(shape, move))
            else:
                out.append(with_points(shape, move))
        for shape in eye if eyes else shut:
            out.append(shifted(carried(shape, move), look, 0))
        return out
    calm = [pose(1 + .035 * wave(t)) for t in cycle(12)]
    blink = [pose(1 + .035 * wave(t), eyes=False) for t in (0, 1 / 12)]
    look = [pose(1 + .035 * wave(t), look=5 * min(1, 4 * min(t, 1 - t))) for t in cycle(12)]
    idle = calm + blink + calm[2:] + look
    walk = [pose(1 - .17 * wave(t), 5.5 * wave(t, .22)) for t in cycle(12)]
    jump = [pose(sy, lean) for sy, lean in ((.82, 0), (.68, 0), (.62, 0), (.95, 2), (1.28, 3), (1.24, 3), (1.14, 2), (1.06, 1), (1, 0))]
    hurt = [pose(sy, lean, False) for sy, lean in ((.8, -6), (.66, -8), (.74, -7), (.95, -3), (1.08, 1), (1.03, 1), (1, 0))]
    die = ending([pose(.7, eyes=False), pose(.42, eyes=False), flat, flat, flat, flat])
    return {'idle': (idle, LOOP.format(12)), 'walk': (walk, LOOP.format(16)), 'jump': (jump, ONCE.format(24)),
            'hurt': (hurt, ONCE.format(20)), 'die': (die, ONCE.format(20))}


def snail(d):
    inner = d('snail_walk_a')
    shut = d('snail_rest', 7)[0]
    shell = d('snail_shell')

    def pose(t, long=0., head=0., eyes=True, inside=0., tilt=0., sy=1.):
        def body(p):
            out = p.copy()
            front = ((44 - p[:, 0]) / 40).clip(0, 1)
            high = ((58 - p[:, 1]) / 22).clip(0, 1)
            out[:, 0] -= front * long
            out[:, 1] += front * high * head
            out[:, 0] += (40 - out[:, 0]).clip(0) * inside
            out[:, 1] = 60 - (60 - out[:, 1]) * (1 - .35 * inside * high) * sy
            return out
        lift = lambda s: turned(s, (42, 54), tilt, 1, sy)
        out = []
        for i, shape in enumerate(inner):
            if i in (3, 4, 7, 8):
                out.append(lift(shape))
            elif i == 6:
                out.append(carried(shape if eyes else shut, body))
            else:
                out.append(with_points(shape, body))
        return out
    calm = [pose(t, .8 * wave(t), 1.2 * wave(t, .1), tilt=.8 * wave(t, .2)) for t in cycle(12)]
    blink = [pose(t, .8 * wave(t), 1.2 * wave(t, .1), False, tilt=.8 * wave(t, .2)) for t in (0, 1 / 12)]
    walk = [pose(t, 3.4 * wave(t), 2.6 * wave(t, .3), tilt=3 * wave(t, .35), sy=1 - .03 * wave(t)) for t in cycle(12)]
    hide = [pose(0, 0, 3, False, .3, 2), pose(0, 0, 6, False, .62, 3), pose(0, 0, 6, False, .85, 1, .97),
            [with_points(s, blob(.86)) for s in shell], [with_points(s, blob(1.06)) for s in shell], shell]
    hurt = [pose(0, sy=sy, eyes=False, tilt=tilt, head=2) for sy, tilt in ((.84, 6), (.76, 9), (.84, 7), (1.04, 2), (1, 0))]
    die = ending([pose(0, 0, 3, False, .4, 6), [with_points(s, blob(.8)) for s in shell], [with_points(s, blob(.55)) for s in shell]])
    return {'idle': (calm + blink + calm[2:] + calm, LOOP.format(12)), 'walk': (walk, LOOP.format(12)),
            'hide': (hide, ONCE.format(20)), 'peek': (hide[::-1] + [pose(0)], ONCE.format(14)),
            'hurt': (hurt, ONCE.format(18)), 'die': (die, ONCE.format(20))}


def ladybug(d):
    inner = d('ladybug_walk_a')
    shut = d('ladybug_rest', 6)[0]
    fly = d('ladybug_fly')

    def pose(t, amount=1., eyes=True, sy=1., lean=0.):
        bob = 1.6 * amount * wave(2 * t)

        def body(p):
            out = p.copy()
            high = ((62 - p[:, 1]) / 30).clip(0, 1)
            front = ((40 - p[:, 0]) / 36).clip(0, 1)
            out[:, 0] -= front * 1.6 * amount * wave(t)
            out[:, 1] -= high * (bob + front * 1.4 * amount * wave(t, .2))
            # Small steps run along below.
            low = ((p[:, 1] - 52) / 8).clip(0, 1)
            out[:, 1] -= low * amount * 1.5 * (np.sin(p[:, 0] / 54 * TAU * 2 + TAU * t) + 1) * .5
            return blob(sy, lean)(out)
        out = []
        for i, shape in enumerate(inner):
            if i >= 5:
                s = turned(shape, (54, 54), 2.6 * amount * wave(2 * t, .15))
                s = shifted(s, 0, -bob * .8)
                out.append(with_points(s, blob(sy, lean)))
            elif i == 4:
                out.append(carried(shape if eyes else shut, body))
            else:
                out.append(with_points(shape, body))
        return out

    def flying(t):
        out = []
        for i, shape in enumerate(fly):
            up = 1.5 * wave(t)
            if i >= 6:
                shape = turned(shape, (55, 42), 9 * wave(2 * t) - 2)
            elif i == 0:
                shape = turned(shape, (50, 45), -7 * wave(2 * t))
            out.append(shifted(shape, 0, up))
        return out
    calm = [pose(t, .35) for t in cycle(12)]
    blink = [pose(t, .35, False) for t in (0, 1 / 12)]
    walk = [pose(t) for t in cycle(12)]
    hurt = [pose(0, 0, False, sy, lean) for sy, lean in ((.82, -5), (.72, -7), (.8, -6), (1.05, 0), (1, 0))]
    die = ending([pose(0, 0, False, .7), pose(0, 0, False, .45), pose(0, 0, False, .36)])
    return {'idle': (calm + blink + calm[2:] + calm, LOOP.format(10)), 'walk': (walk, LOOP.format(20)),
            'fly': ([flying(t) for t in cycle(8)], LOOP.format(24)),
            'hurt': (hurt, ONCE.format(18)), 'die': (die, ONCE.format(20))}


def bee(d):
    inner = d('bee_a')
    shut = d('bee_rest', 10)[0]

    def pose(t, flap, bob=0., lean=0., eyes=True, sy=1., curl=0.):
        beat = .5 + .5 * math.cos(TAU * flap)
        out = []
        for i, shape in enumerate(inner):
            if i == 3:
                shape = turned(shape, (30, 34), -26 * (1 - beat), 1, 1 - .15 * (1 - beat))
            elif i == 10:
                shape = turned(shape, (31, 34), 30 * (1 - beat), 1, 1 - .15 * (1 - beat))
            elif i in (0, 1):
                shape = turned(shape, (46, 40), 6 * wave(t, .2) + curl)
            elif i == 8 and not eyes:
                continue
            elif i == 9 and not eyes:
                shape = shut
            if i not in (3, 10):
                shape = with_points(shape, blob(sy, base=53))
            out.append(shifted(turned(shape, (30, 38), lean), 0, bob))
        return out
    idle = [pose(t, 2 * t, 1.6 * wave(t)) for t in cycle(12)]
    walk = [pose(t, 2 * t, 1.6 * wave(t), -9) for t in cycle(12)]
    # Turns the sting to the front and thrusts.
    strike = [pose(0, i / 5, bob, lean, True, sy, curl) for i, (bob, lean, sy, curl) in enumerate((
        (-2, -14, 1, 0), (-5, -20, 1.04, 4), (-6, 30, 1.05, 14), (-3, 96, .9, 24), (-1, 104, .86, 26), (-2, 98, .95, 22),
        (-3, 62, 1, 12), (-1, 24, 1, 4), (0, 0, 1, 0)))]
    hurt = [pose(0, .5, 0, lean, False, sy) for lean, sy in ((14, .86), (22, .8), (16, .9), (6, 1.04), (0, 1))]
    die = ending([pose(0, .5, 2, 20, False, .85), pose(0, .5, 6, 45, False, .7), pose(0, .5, 9, 80, False, .6)], 40)
    return {'idle': (idle, LOOP.format(30)), 'walk': (walk, LOOP.format(30)),
            'strike': (strike, ONCE.format(18) + ', events = { 3 = "hit", 6 = "cancel" }'),
            'hurt': (hurt, ONCE.format(18)), 'die': (die, ONCE.format(20))}


def frog(d):
    sit = d('frog_idle')
    leap = d('frog_jump')
    lids = d('frog_rest', 9, 10)       # Right and left, in the drawing of the leap.

    def pose(sy=1., lean=0., eyes=True, throat=0.):
        move = blob(sy, lean)
        out = []
        for i, shape in enumerate(sit):
            if i in (7, 8, 9, 10):
                if eyes:
                    out.append(carried(shape, move))
                elif i in (7, 9):
                    lid = lids[0 if i == 7 else 1]
                    away = centre(shape) - centre(lid)
                    out.append(carried(shifted(lid, *(away + (0, 1))), move))
            elif i in (5, 6):
                out.append(carried(shape, move, .8))
            elif i == 4:
                out.append(turned(with_points(shape, move), (28, 44), 0, 1 + throat, 1 + throat * .5))
            else:
                out.append(with_points(shape, move))
        return out

    def air(sy=1., lean=0., up=0., legs=0., eyes=True):
        out = []
        for i, shape in enumerate(leap):
            if i in (0, 1):
                shape = turned(shape, (34, 40), legs * (1 if i else .7))
            elif i in (10, 11):
                shape = turned(shape, (24, 34), legs * .8)
            elif i in (6, 7, 8, 9) and not eyes:
                if i in (6, 8):
                    shape = lids[0 if i == 6 else 1]
                else:
                    continue
            out.append(shifted(turned(with_points(shape, blob(sy, base=60)), (32, 40), lean), 0, up))
        return out
    calm = [pose(1 + .025 * wave(t), throat=.05 * max(0, wave(2 * t))) for t in cycle(14)]
    blink = [pose(1 + .025 * wave(t), eyes=False) for t in (0, 1 / 14)]
    crouch = [pose(.86), pose(.72), pose(.66)]
    land = [pose(.7), pose(.66), pose(.8), pose(.98), pose(1.06), pose(1.02)]
    hop = [air(1.12, 6, -3), air(1.1, 4, -13, -6), air(1.04, 0, -18, -8), air(1, -4, -19, -4), air(1, -8, -15), air(1.04, -10, -6, 6)]
    hurt = [pose(sy, lean, False) for sy, lean in ((.8, -5), (.68, -7), (.76, -6), (1.04, 0), (1, 0))]
    die = ending([pose(.68, 0, False), pose(.42, 0, False), pose(.3, 0, False), pose(.3, 0, False)])
    return {'idle': (calm + blink + calm[2:] + calm, LOOP.format(12)),
            'walk': ([pose()] + crouch + hop + land + [pose()] * 3, LOOP.format(20)),
            'jump': (crouch + [air(1.16, 8), air(1.12, 6), air(1.05, 2)], ONCE.format(24)),
            'fall': ([air(1.03, -8 + 2 * wave(t), 0, 6 * wave(t)) for t in cycle(6)], LOOP.format(12)),
            'land': (land + [pose()], ONCE.format(20)),
            'hurt': (hurt, ONCE.format(18)), 'die': (die, ONCE.format(20))}


def mouse(d):
    inner = d('mouse_walk_a')
    shut = d('mouse_rest', 7)[0]

    def pose(t, amount=1., eyes=True, sy=1., lean=0., sniff=0., ear=0.):
        up = amount * 2.2 * (.5 - .5 * math.cos(2 * TAU * t))
        long = 1 + .05 * amount * wave(2 * t)

        def body(p):
            out = blob(sy / long, lean, sx=long * (1 + (1 - sy) * .62))(p)
            out[:, 1] -= up * ((60 - p[:, 1]) / 20).clip(0, 1) + up * .35
            return out
        out = []
        for i, shape in enumerate(inner):
            if i == 1:
                shape = turned(shape, (52, 56), amount * 13 * wave(t) + 4 * ear)
                shape = with_points(shape, body)
            elif i in (0, 7):
                shape = turned(shape, (28, 42), ear + amount * 6 * wave(2 * t, .2))
                shape = with_points(shape, body)
            elif i in (5, 6):
                if not eyes and i == 6:
                    continue
                shape = carried(shape if eyes else shut, body)
            elif i == 4:
                shape = shifted(carried(shape, body), -sniff, -sniff * .6)
            else:
                shape = with_points(shape, body)
            out.append(shape)
        return out
    sniff = [pose(t, .0, sniff=1.4 * max(0, wave(4 * t)), sy=1 + .02 * wave(t)) for t in cycle(12)]
    calm = [pose(t, .0, sy=1 + .02 * wave(t), ear=5 * wave(t)) for t in cycle(12)]
    blink = [pose(t, .0, False, sy=1 + .02 * wave(t)) for t in (0, 1 / 12)]
    hurt = [pose(0, 0, False, sy, lean) for sy, lean in ((.8, -5), (.68, -7), (.78, -6), (1.05, 0), (1, 0))]
    die = ending([pose(0, 0, False, .68), pose(0, 0, False, .42), pose(0, 0, False, .34)])
    return {'idle': (sniff + blink + calm[2:] + calm, LOOP.format(12)), 'walk': ([pose(t) for t in cycle(12)], LOOP.format(30)),
            'hurt': (hurt, ONCE.format(18)), 'die': (die, ONCE.format(20))}


def fish(d):
    inner = d('fish_blue_swim_a')
    shut = shifted(d('fish_blue_rest', 10)[0], -1, 0)

    def pose(t, amount=1., eyes=True, lean=0., sy=1.):
        def move(p):
            out = p.copy()
            back = (p[:, 0] - 38).clip(0)
            swing = amount * wave(t)
            out[:, 0] = p[:, 0] - back * (.24 + .24 * swing) * min(1, amount)
            out[:, 1] = 34 + (p[:, 1] - 34) * sy + back * .10 * amount * wave(t, .25)
            return out
        out = []
        for i, shape in enumerate(inner):
            if i in (2, 3):
                shape = turned(shape, (22, 40), 7 * amount * wave(t, .1))
            elif i in (4, 5):
                shape = turned(shape, (22, 24), -5 * amount * wave(t, .3))
            if i in (8, 9):
                if not eyes and i == 9:
                    continue
                shape = carried(shape if eyes else shut, move)
            else:
                shape = with_points(shape, move)
            out.append(turned(shape, (30, 34), lean + 2.5 * amount * wave(t, .4)))
        return out
    calm = [pose(t, .5) for t in cycle(12)]
    blink = [pose(t, .5, False) for t in (0, 1 / 12)]
    swim = [pose(t) for t in cycle(12)]
    hurt = [pose(0, 0, False, lean, sy) for lean, sy in ((10, .86), (16, .78), (10, .9), (3, 1.05), (0, 1))]
    die = ending([pose(0, 0, False, 20, .9), pose(0, 0, False, 60, .8), pose(0, 0, False, 110, .8), pose(0, 0, False, 150, .8)], 36)
    return {'idle': (calm + blink + calm[2:] + calm, LOOP.format(12)), 'swim': (swim, LOOP.format(18)), 'walk': (swim, LOOP.format(18)),
            'hurt': (hurt, ONCE.format(18)), 'die': (die, ONCE.format(20))}


def barnacle(d):
    inner = d('barnacle_attack_a')
    shut = shifted(d('barnacle_attack_rest', 8)[0], 0, -10)

    def pose(sy=1., open=0., eyes=True, look=0.):
        move = blob(sy, base=66)
        out = []
        for i, shape in enumerate(inner):
            if i in (0, 1):
                side = 1 if i == 0 else -1
                shape = turned(shape, (32 + 12 * side, 30), open * side)
                top = move(centre(shape)[None] * 0 + (32, 24))[0] - (32, 24)
                shape = shifted(shape, *top)
            elif i in (6, 7):
                if not eyes and i == 7:
                    continue
                shape = shifted(carried(shape if eyes else shut, move), look if eyes else 0, 0)
            elif i in (2, 3):
                shape = with_points(shape, move)
            else:
                shape = carried(shape, move)
            out.append(shape)
        return out
    calm = [pose(1 + .03 * wave(t), 4 * wave(t, .2)) for t in cycle(12)]
    blink = [pose(1 + .03 * wave(t), 4 * wave(t, .2), False) for t in (0, 1 / 12)]
    look = [pose(1 + .03 * wave(t), 4 * wave(t, .2), look=4 * wave(t)) for t in cycle(12)]
    strike = [pose(*p) for p in ((.92, 8), (.8, 18), (.74, 24), (.76, 26), (1.2, -10), (1.26, -24), (1.2, -26), (1.08, -16), (.98, -4), (1, 0))]
    hurt = [pose(sy, 12, False) for sy in (.82, .7, .8, 1.06, 1)]
    die = ending([pose(.7, 14, False), pose(.45, 20, False), pose(.36, 24, False)])
    return {'idle': (calm + blink + calm[2:] + look, LOOP.format(12)),
            'strike': (strike, ONCE.format(18) + ', events = { 4 = "hit", 7 = "cancel" }'),
            'hurt': (hurt, ONCE.format(18)), 'die': (die, ONCE.format(20))}


def crusher(d):
    calm, fall, rest = d('block_idle'), d('block_fall'), d('block_rest')

    def pose(what, sy=1., look=0.):
        move = blob(sy)
        eyes = {id(s) for s in calm[10:]} | {id(s) for s in fall[9:]} | {id(s) for s in rest[10:]}
        return [shifted(carried(s, move), look, 0) if id(s) in eyes else with_points(s, move) for s in what]
    breath = [pose(rest, 1 + .015 * wave(t)) for t in cycle(12)]
    awake = [pose(calm, 1 + .015 * wave(t), 3.5 * wave(t)) for t in cycle(16)]
    blink = [pose(rest), pose(rest)]
    return {'idle': (awake[:8] + blink + awake[8:], LOOP.format(12)), 'sleep': (breath, LOOP.format(8)),
            'wake': ([pose(rest, .96), pose(calm, 1.06), pose(calm, 1.02), pose(fall, .92), pose(fall, .88)], ONCE.format(14)),
            'fall': ([pose(fall, 1.05), pose(fall, 1.07)], LOOP.format(12)),
            'land': ([pose(fall, sy) for sy in (.8, .72, .84, 1.05, 1.02, 1)], ONCE.format(24))}


def saw(d):
    inner = d('saw_a')
    pose = lambda turn: [turned(s, (32, 32), turn) if i < 2 else s for i, s in enumerate(inner)]
    return {'idle': ([pose(360 / 8 * t) for t in cycle(5)], LOOP.format(30))}


ALL = {
    # name: how it is made, where its entity is in the drawing, what it is
    'slime': (slime, GROUND, 'A slime. It crawls, jumps, and is flat when somebody was on it.'),
    'spiky': (lambda d: slime(d, 'spike', 3), GROUND, 'A slime with a spike, which nobody can jump on.'),
    'snail': (snail, GROUND, 'A snail. `hide` draws it into its shell, and `peek` brings it out again.'),
    'ladybug': (ladybug, GROUND, 'A ladybug that walks, and can `fly`.'),
    'bee': (bee, 36, 'A bee. Its entity is in its middle. `strike` thrusts the sting to the front.'),
    'frog': (frog, GROUND, 'A frog. `walk` is a small hop on the spot. For real ones play `jump`, `fall` and `land`.'),
    'mouse': (mouse, GROUND, 'A mouse, fast and small.'),
    'fish': (fish, 34, 'A fish. Its entity is in its middle.'),
    'barnacle': (barnacle, 64, 'A mouth in the ground. `strike` snaps upwards.'),
    'crusher': (crusher, 32, 'A block that sleeps, wakes, falls and lands. Its entity is in its middle.'),
    'saw': (saw, 32, 'A blade that turns. Its entity is in its middle.'),
}


def main(source, out, names):
    d = Drawings(source)
    for name in names or ALL:
        make, at, about = ALL[name]
        clips = {}
        for clip, (frames, rest) in make(d).items():
            drawings = {}
            pictures = []
            for shapes in frames:
                if id(shapes) not in drawings:
                    image = drawn(shapes)
                    drawings[id(shapes)] = ground_cut(image) if at > 60 else image
                pictures.append(drawings[id(shapes)])
            clips[clip] = (pictures, rest)
        mirrored = (BOX[0] + (BOX[0] + BOX[2] - 32), BOX[1], BOX[2], BOX[3])
        size, bytes = pack(f'{out}/{name}', f'# {about} It looks to the right.\n', clips, (mirrored[0], at), BOX)
        print(name, size, bytes, {clip: len(frames) for clip, (frames, _) in clips.items()}, flush=True)


if __name__ == '__main__':
    main(sys.argv[1], sys.argv[2], sys.argv[3:])
