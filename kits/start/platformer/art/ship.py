"""The ship and its eight parts: `python3 ship.py OUT`. All parts have the same origin, the ground below the middle of the
ship, so that they fit together where they are put on top of each other. 64 units of the drawing are one of the world.
"""
import math
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '../../../flat/platformer/art'))
from shapes import LINE, TAU, outlined, picture, polygon, turned  # noqa: E402

from PIL import Image  # noqa: E402

WHITE, SHADE, LIGHT = (0xEE, 0xF2, 0xF8), (0xC6, 0xD0, 0xE0), (0xFF, 0xFF, 0xFF)
RED, DEEP, PINK = (0xF4, 0x6A, 0x5E), (0xC9, 0x4A, 0x48), (0xFF, 0x9C, 0x8C)
GOLD, OCHRE = (0xFF, 0xCF, 0x4D), (0xE5, 0x9F, 0x34)
BLUE, SKY, DARK = (0x5F, 0xB8, 0xF0), (0xB5, 0xE4, 0xFF), (0x3E, 0x4A, 0x66)
STEEL, GREY = (0x9A, 0xA7, 0xBC), (0x74, 0x80, 0x97)


def oval(x, y, wide, high, fill, start=0., end=1.):
    turns = np.linspace(start, end, 65)
    return polygon([(x + math.cos(TAU * t) * wide, y + math.sin(TAU * t) * high) for t in turns], fill)


def box(left, top, right, low, round, fill):
    points = []
    for x, y, first in ((right - round, low - round, 0), (left + round, low - round, 1),
                        (left + round, top + round, 2), (right - round, top + round, 3)):
        points += [(x + math.cos(TAU * (first + i / 8) / 4) * round, y + math.sin(TAU * (first + i / 8) / 4) * round) for i in range(9)]
    return polygon(points, fill)


def curve(*corners, steps=24):
    """Through quadratic curves: a point, then pairs of a handle and the next point."""
    points, at = [corners[0]], corners[0]
    for i in range(1, len(corners) - 1, 2):
        handle, to = corners[i], corners[i + 1]
        for k in range(1, steps + 1):
            t = k / steps
            points.append(tuple((1 - t) ** 2 * a + 2 * t * (1 - t) * h + t * t * b for a, h, b in zip(at, handle, to)))
        at = to
    return points


# The hull is round like an egg, from y = -262 above to -58 below.
SIDE = curve((-46, -58), (-92, -130), (-52, -208), (-46, -222), (-40, -232))
def hull(fill, inset=0, left=True, right=True):
    side = [(x + inset if left else x, y) for x, y in SIDE]
    other = [(-x - inset if right else -x, y) for x, y in SIDE]
    return polygon(side + other[::-1], fill)


def shaded(whole, dark, fill, by):
    """What is left of `whole` when it is moved to the left is light, and the rest is dark."""
    return [dict(whole, fill=dark), polygon([(x * .86 - by, y) for x, y in whole['parts'][0]], fill)]


def fin(side):
    whole = curve((side * 50, -128), (side * 118, -112), (side * 112, -14), (side * 104, -8), (side * 94, -16),
                  (side * 78, -52), (side * 48, -58))
    inner = [(x * .86 + side * 8 * (1 if side < 0 else .4), y * .9 - 10) for x, y in whole]
    return outlined([polygon(whole, DEEP), polygon(inner, RED), polygon(curve((side * 62, -112), (side * 88, -100), (side * 94, -66), (side * 84, -92), (side * 62, -104)), PINK)])


PARTS = {
    'hull': outlined(shaded(hull(WHITE), SHADE, WHITE, 7) + [
        polygon(curve((-52, -92), (-78, -140), (-50, -196), (-62, -140), (-44, -92)), LIGHT),
        polygon([(-63, -92), (63, -92), (57, -80), (-57, -80)], STEEL),
        # Where parts are missing it is dark inside.
        oval(0, -172, 27, 27, DARK), box(-21, -128, 21, -76, 9, DARK), box(34, -150, 56, -112, 6, DARK),
    ]) + [],
    'antenna': outlined([box(-3.5, -330, 3.5, -276, 3, GREY), oval(0, -334, 10, 10, OCHRE), oval(-2, -336, 7, 7, GOLD),
                         box(-14, -283, 14, -272, 4, STEEL)]),
    'fin-left': fin(-1),
    'fin-right': fin(1),
    'window': outlined([oval(0, -172, 30, 30, OCHRE), oval(-1.5, -174, 27, 27, GOLD), oval(0, -172, 20, 20, LINE), oval(0, -172, 17.5, 17.5, BLUE),
                        polygon(curve((-14, -176), (-10, -190), (4, -188), (-6, -182), (-8, -168), (-13, -168), (-14, -176)), SKY),
                        oval(7, -163, 3, 3, SKY)]),
    'door': outlined([box(-24, -131, 24, -73, 11, DEEP), box(-24, -131, 19, -75, 11, RED), box(-13, -121, 13, -100, 6, LINE),
                      box(-10.5, -118.5, 10.5, -102.5, 4, SKY), oval(13, -90, 3.6, 3.6, GOLD)]),
    'tank': outlined([box(32, -156, 60, -104, 11, OCHRE), box(32, -156, 54, -106, 10, GOLD), box(29, -145, 63, -138, 2, GREY),
                      box(29, -121, 63, -114, 2, GREY), box(38, -134, 43, -125, 2, (0xFF, 0xF0, 0xB8))]),
    'nose': outlined(shaded(polygon(curve((-42, -230), (-28, -282), (0, -290), (28, -282), (42, -230), (0, -218), (-42, -230)), RED), DEEP, RED, 4) + [
        polygon(curve((-28, -238), (-22, -270), (-6, -278), (-16, -262), (-19, -237), (-24, -236), (-28, -238)), PINK)]),
    'engine': outlined([polygon([(-34, -60), (34, -60), (28, -42), (-28, -42)], GREY), polygon([(-34, -60), (26, -60), (20, -42), (-28, -42)], STEEL),
                        polygon(curve((-26, -42), (-38, -28), (-40, -16), (0, -8), (40, -16), (38, -28), (26, -42)), OCHRE),
                        polygon(curve((-26, -42), (-38, -28), (-40, -16), (-10, -10), (22, -13), (26, -28), (16, -42)), GOLD),
                        polygon(curve((-20, -39), (-29, -28), (-31, -19), (-24, -18), (-22, -27), (-13, -39)), (0xFF, 0xF0, 0xB8))]),
}
ORDER = ['engine', 'fin-left', 'fin-right', 'antenna', 'hull', 'nose', 'tank', 'window', 'door']
SCALE = 2.
AREA = (-130, -356, 260, 364)


def crop(image):
    return image.getchannel('A').point(lambda v: 255 if v > 2 else 0).getbbox()


def main(out):
    frames, pivots, pictures = [], [], []
    for name in ORDER:
        whole = picture(PARTS[name], AREA, SCALE)
        around = crop(whole)
        pictures.append((name, whole.crop(around), around))
    pictures.sort(key=lambda one: -one[1].height)
    x = y = high = 0
    sheet = Image.new('RGBA', (1024, 1024), LINE + (0,))
    for name, one, around in pictures:
        if x + one.width > 1024:
            x, y, high = 0, y + high + 2, 0
        sheet.paste(one, (x, y))
        frames.append(f'{name} = [{x}, {y}, {one.width}, {one.height}]')
        px, py = -AREA[0] * SCALE - around[0], -AREA[1] * SCALE - around[1]
        pivots.append(f'{name} = [{px / one.width:.4f}, {1 - py / one.height:.4f}]')
        x, high = x + one.width + 2, max(high, one.height)
    box = crop(sheet)
    sheet.crop((0, 0, box[2], box[3])).save(f'{out}/ship.webp', quality=86, method=6, exact=True)
    with open(f'{out}/ship.toml', 'w') as text:
        text.write('# The ship of the hero, in nine parts. The pivot of all of them is the ground below the middle of the ship. Drawn by\n'
                   '# art/ship.py.\npixels_per_unit = 128\nfilter = "smooth"\n\n[frames]\n' + '\n'.join(frames) + '\n\n[pivots]\n' + '\n'.join(pivots) + '\n')


if __name__ == '__main__':
    main(sys.argv[1])
