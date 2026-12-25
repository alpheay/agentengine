"""The Slime King: `python3 king.py OUT`. Everything is drawn here, on a square of 64 units whose ground is at 60, and he is
three units of the world wide. His outer line is as thick as that of all others.
"""
import math
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '../../../flat/platformer/art'))
from shapes import LINE, TAU, outlined, pack, picture, polygon, turned, with_points  # noqa: E402
from ship import box, curve, oval  # noqa: E402

BODY, DARK, SHINE = (0xBA, 0x6B, 0xE9), (0x93, 0x4B, 0xC9), (0xD6, 0x99, 0xFA)
GOLD, OCHRE, PALE = (0xFF, 0xCF, 0x4D), (0xE5, 0x9F, 0x34), (0xFF, 0xF0, 0xB8)
WHITE, RED, INK, MOUTH = (0xFF, 0xFF, 0xFF), (0xE5, 0x43, 0x41), (0x35, 0x35, 0x41), (0x6B, 0x2A, 0x5E)
GROUND, WIDE = 60., 3.
AREA = (-24, -34, 112, 98)
SCALE = 4.     # Pixels of the picture for each unit of this drawing: three units of the world are 64 of them.
LINE_WIDE = 4 / WIDE


def dome(grow=0.):
    return curve((5 - grow, 50), (4 - grow, 20 - grow), (32, 20 - grow), (60 + grow, 20 - grow), (59 + grow, 50),
                 (59 + grow, 60), (50, 60), (32, 60.01), (14, 60), (5 - grow, 60), (5 - grow, 50))


def wave(t, late=0.):
    return math.sin(TAU * (t - late))


def cycle(count):
    return [i / count for i in range(count)]


def star(x, y, size, turn):
    points = [(x + math.sin(TAU * i / 10 + turn) * size * (1 if i % 2 == 0 else .45),
               y - math.cos(TAU * i / 10 + turn) * size * (1 if i % 2 == 0 else .45)) for i in range(10)]
    return polygon(points, GOLD)


def king(sy=1., lean=0., look=(0., 0.), eyes='angry', mouth='grin', crown=0., tilt=0., stars=None, red=0.):
    """`crown` is how far that has jumped off, and `stars` go around his head when he is dizzy."""
    sx = 1 + (1 - sy) * .5
    mix = lambda one, other: tuple(round(a * (1 - red) + b * red) for a, b in zip(one, other))

    def soft(p):
        up = GROUND - p[:, 1]
        return np.stack([32 + (p[:, 0] - 32) * sx + lean * (up / 40).clip(0) ** 1.3, GROUND - up * sy], 1)

    def at(x, y):
        return soft(np.array([[x, y]], float))[0]

    def there(shape, x, y):
        """Goes along with the body and keeps its form."""
        by = at(x, y) - (x, y)
        return with_points(shape, lambda p: p + by)

    body = [with_points(polygon(dome(), mix(DARK, (0xA8, 0x36, 0x4E))), soft),
            with_points(polygon(curve((5, 48), (5, 20), (32, 20), (59, 20), (59, 48), (57, 55), (48, 55), (32, 56), (16, 55), (7, 55), (5, 48)), mix(BODY, (0xE0, 0x58, 0x66))), soft),
            with_points(polygon(curve((9, 42), (10, 24), (32, 22.5), (18, 27), (15, 40), (13, 47), (9, 42)), mix(SHINE, (0xFF, 0x9C, 0x9A))), soft),
            with_points(oval(50, 32, 3.4, 4.6, mix(SHINE, (0xFF, 0x9C, 0x9A))), soft)]
    face = []
    for x, side in ((22.5, 1), (42.5, -1)):
        if eyes == 'dizzy':
            for turn in (45, -45):
                face.append(there(turned(box(x - 5, 39.2, x + 5, 41.6, 1.1, INK), (x, 40.4), turn), x, 40))
            continue
        if eyes == 'shut':
            face.append(there(turned(box(x - 5, 39.2, x + 5, 41.6, 1.1, INK), (x, 40.4), side * 18), x, 40))
            continue
        face += [there(oval(x, 40, 6.6, 7.4, INK), x, 40), there(oval(x, 40, 5.4, 6.2, WHITE), x, 40),
                 there(oval(x + look[0] * 2.4 + side * .6, 40.8 + look[1] * 2.6, 2.7, 3.2, INK), x, 40),
                 there(oval(x + look[0] * 2.4 + side * .6 + 1, 39.6 + look[1] * 2.6, .95, 1.1, WHITE), x, 40)]
        # Brows that mean it.
        face.append(there(turned(box(x - 8, 30.8, x + 8, 34.2, 1.6, INK), (x, 33), side * (22 if eyes == 'angry' else -12)), x, 40))
    if mouth == 'grin':
        face += [there(polygon(curve((21, 50), (32, 53), (43, 50), (41, 57), (32, 57), (23, 57), (21, 50)), INK), 32, 52),
                 there(polygon(curve((23, 51.4), (32, 54), (41, 51.4), (39, 55.6), (32, 55.6), (25, 55.6), (23, 51.4)), WHITE), 32, 52)]
    elif mouth == 'open':
        face += [there(oval(32, 52, 8, 5.4, INK), 32, 52), there(oval(32, 52, 6.6, 4.1, MOUTH), 32, 52),
                 there(polygon([(27, 48.6), (30, 48.2), (28.6, 51)], WHITE), 32, 52), there(polygon([(34, 48.2), (37, 48.6), (35.4, 51)], WHITE), 32, 52)]
    elif mouth == 'wave':
        face += [there(polygon(curve((23, 51), (27, 47), (32, 51), (37, 55), (41, 51), (41, 54), (41, 53), (37, 57.5), (32, 53.5), (27, 49.5), (23, 53.5), (23, 53), (23, 51)), INK), 32, 52)]
    top = at(32, 20.5)
    spikes = [(18.5, 22), (15, 6), (24, 13), (32, 1), (40, 13), (49, 6), (45.5, 22)]
    metal = [polygon(spikes, OCHRE), polygon([(18.5, 22), (15.6, 8), (24, 14.6), (31, 3.6), (32, 14), (40, 22)], GOLD),
             box(17.5, 17.5, 46.5, 23.5, 1.6, OCHRE), box(17.5, 17.5, 44, 22.3, 1.4, GOLD), oval(32, 20.4, 2.5, 2.2, RED), oval(24, 20.4, 1.5, 1.5, (0x5F, 0xB8, 0xF0)),
             oval(40, 20.4, 1.5, 1.5, (0x5F, 0xB8, 0xF0)), oval(15, 6.4, 2, 2, PALE), oval(32, 1.6, 2.2, 2.2, PALE), oval(49, 6.4, 2, 2, PALE)]
    metal = [with_points(turned(s, (32, 22), tilt), lambda p: p + (top - (32, 20.5)) + (0, -crown)) for s in metal]
    out = outlined(metal, LINE_WIDE) + outlined(body, LINE_WIDE) + face
    if stars is not None:
        ring = [star(32 + lean + math.cos(TAU * (stars + i / 4)) * 24, top[1] - 24 + math.sin(TAU * (stars + i / 4)) * 6, 5, stars) for i in range(4)]
        out += [s for one in ring for s in outlined([one], LINE_WIDE * .8)]
    return out


def burst(t):
    """He goes apart into drops, from 0 to 1."""
    shapes = []
    for i in range(13):
        a = TAU * i / 13 + .3
        far = 12 + 40 * t ** .55
        r = (9 if i % 3 else 13) * (1 - t) ** .6
        x, y = 32 + math.cos(a) * far, 40 + math.sin(a) * far * .72 + 14 * t * t
        if r > .6:
            shapes.append(oval(x, min(y, 58), r, r, BODY if i % 2 else SHINE))
    return shapes


def crest(t):
    """The wave that goes along the ground when he lands. It runs to the right."""
    up = 1 + .1 * wave(t)
    form = lambda grow: with_points(polygon(curve((14 - grow, 60), (20, 50), (27, 38 - grow), (42 + grow, 37 - grow), (45 + grow, 46),
                                                  (39 + grow * .5, 45), (38, 50), (43, 57), (48 + grow, 60), (32, 60.01), (14 - grow, 60)), DARK if grow else BODY),
                                    lambda p: np.stack([p[:, 0], GROUND - (GROUND - p[:, 1]) * up], 1))
    drops = [oval(47 + 3 * wave(t, .2), 38 - 5 * t, 2.4, 2.4, SHINE), oval(20 - 4 * t, 45 - 6 * t, 1.8, 1.8, SHINE)]
    shine = with_points(polygon(curve((20, 57), (24, 48), (30, 42), (35, 41), (29, 47), (25, 57), (20, 57)), SHINE), lambda p: np.stack([p[:, 0], GROUND - (GROUND - p[:, 1]) * up], 1))
    return outlined([form(0)] + drops, LINE_WIDE) + [shine]


def main(out):
    draw = lambda shapes: picture(shapes, AREA, SCALE, 2)
    calm = [king(1 + .03 * wave(t), look=(.7, 0)) for t in cycle(10)]
    clips = {
        'idle': (calm, 'fps = 11, mode = "loop"'),
        'crouch': ([king(sy, look=(.7, .3), mouth='open') for sy in (.9, .78, .7, .68)], 'fps = 14, mode = "once"'),
        'jump': ([king(sy, look=(.6, -.6), mouth='open', crown=c) for sy, c in ((1.2, 0), (1.18, 0), (1.12, 1), (1.08, 2))], 'fps = 14, mode = "once"'),
        'fall': ([king(1.1, look=(.6, .8), mouth='open', crown=c, tilt=a) for c, a in ((5, -2), (6, 2))], 'fps = 9, mode = "loop"'),
        'land': ([king(sy, look=(.6, 0), eyes=e, crown=c) for sy, e, c in ((.6, 'shut', 0), (.66, 'shut', 5), (.86, 'angry', 4), (1.08, 'angry', 1), (1., 'angry', 0))], 'fps = 18, mode = "once"'),
        'dizzy': ([king(1 + .03 * wave(2 * t), 4 * wave(t), eyes='dizzy', mouth='wave', tilt=10 * wave(t, .1), stars=t) for t in cycle(10)], 'fps = 10, mode = "loop"'),
        'charge': ([king(.94 + .07 * wave(t), 7, look=(1, .2), mouth='grin', tilt=5) for t in cycle(6)], 'fps = 18, mode = "loop"'),
        'hurt': ([king(sy, -2, eyes='shut', mouth='open', crown=c, tilt=a) for sy, c, a in ((.45, 0, 0), (.5, 14, 12), (.8, 20, 22), (1.14, 14, 14), (1.05, 6, 6), (1., 0, 0))], 'fps = 16, mode = "once"'),
        'die': ([king(sy, 0, eyes='dizzy', mouth='open', crown=c, tilt=a) for sy, c, a in ((.45, 0, 0), (1.25, 16, 14), (.8, 30, 34), (1.3, 40, 60))] + [burst(t) for t in (.03, .12, .26, .42, .6, .8)] + [[]], 'fps = 14, mode = "once"'),
    }
    clips = {name: ([draw(shapes) for shapes in frames], rest) for name, (frames, rest) in clips.items()}
    about = ('# The Slime King, three units wide. His origin is the ground below his middle, and he looks to the right. Drawn by\n'
             '# art/king.py. Clips: idle crouch jump fall land dizzy charge hurt die.\n')
    waves = {'run': ([draw(crest(t)) for t in cycle(5)], 'fps = 12, mode = "loop"')}
    for name, about, clips in (('king', about, clips), ('wave', '# The wave that the Slime King makes. It runs to the right. Drawn by art/king.py.\n', waves)):
        print(pack(f'{out}/{name}', about, clips, (32, GROUND), AREA, SCALE, 84, 2048))
        with open(f'{out}/{name}.toml') as file:
            text = file.read()
        with open(f'{out}/{name}.toml', 'w') as file:
            file.write(text.replace('pixels_per_unit = 128', f'pixels_per_unit = {SCALE * 64 / WIDE:.3f}'))


if __name__ == '__main__':
    main(sys.argv[1])
