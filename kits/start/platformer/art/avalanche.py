"""The avalanche: `python3 avalanche.py OUT`. Two pictures of rolling snow, `front` and `back`, which move against each
other in the game. 64 units of the drawing are one of the world, and the origin is the front edge at the ground.
"""
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '../../../flat/platformer/art'))
from shapes import LINE, outlined, picture, polygon  # noqa: E402
from ship import crop, oval  # noqa: E402

from PIL import Image  # noqa: E402

WHITE, PALE, BLUE, DEEP = (0xFF, 0xFF, 0xFF), (0xE2, 0xF0, 0xFF), (0xC2, 0xDE, 0xFA), (0xA3, 0xC8, 0xF0)
HIGH, WIDE = 15 * 64, 9 * 64


def wall(seed, light, shade, dark):
    """Lumps along a front that leans forward above, light where the sky is."""
    dice = random.Random(seed)
    lumps = []
    y = 20
    while y > -HIGH + 90:
        r = dice.uniform(50, 92)
        up = -y / HIGH
        x = -r + 26 * math.sin(up * 9 + seed) + 40 * up - 120 * max(0, up - .72)
        lumps.append((x, y, r))
        y -= r * dice.uniform(.8, 1.05)
    around = [oval(x, y, r, r, shade) for x, y, r in lumps]
    body = polygon([(-WIDE, 60)] + [(x, y) for x, y, _ in lumps] + [(-WIDE, lumps[-1][1])], shade)
    shapes = outlined([body] + around)
    for x, y, r in lumps:
        shapes += [oval(x, y, r, r, shade), oval(x - r * .1, y - r * .12, r * .84, r * .84, light)]
    # All of it boils, the lower lumps before the upper ones.
    spots = [(-WIDE + 40 + 96 * i + 48 * (k % 2) + dice.uniform(-26, 26), -HIGH + 110 + 82 * k + dice.uniform(-24, 24)) for k in range(12) for i in range(5)]
    for x, y in spots:
        r = dice.uniform(52, 84)
        shapes += [oval(x + 5, y + 7, r, r, dark), oval(x, y, r, r, shade), oval(x - r * .12, y - r * .14, r * .8, r * .8, light)]
    for _ in range(11):
        x, y, r = dice.uniform(-330, -40), dice.uniform(-HIGH + 260, -10), dice.uniform(9, 20)
        stone = [(x + math.cos(a / 7 * 2 * math.pi) * r * dice.uniform(.8, 1.1), y + math.sin(a / 7 * 2 * math.pi) * r) for a in range(7)]
        shapes += outlined([polygon(stone, (0x8E, 0x9A, 0xB4)), polygon([(px * .75 + (x - 3) * .25, py * .7 + (y - 4) * .3) for px, py in stone], (0xB4, 0xC0, 0xD6))], 3.)
    return shapes


def main(out):
    scale, area = 1.0, (-WIDE, -HIGH, WIDE + 90, HIGH + 40)
    pictures = [('front', wall(3, WHITE, PALE, BLUE)), ('back', wall(8, PALE, BLUE, DEEP))]
    frames, pivots, x = [], [], 0
    sheet = Image.new('RGBA', (1400, 1100), LINE + (0,))
    for name, shapes in pictures:
        one = picture(shapes, area, scale, 3)
        around = crop(one)
        one = one.crop(around)
        sheet.paste(one, (x, 0))
        frames.append(f'{name} = [{x}, 0, {one.width}, {one.height}]')
        pivots.append(f'{name} = [{(WIDE * scale - around[0]) / one.width:.4f}, {1 - (HIGH * scale - around[1]) / one.height:.4f}]')
        x += one.width + 2
    box = crop(sheet)
    sheet.crop((0, 0, box[2], box[3])).save(f'{out}/avalanche.webp', quality=82, method=6, exact=True)
    with open(f'{out}/avalanche.toml', 'w') as text:
        text.write('# Rolling snow, fifteen units high. The pivot is its front edge at the ground. Drawn by art/avalanche.py.\n'
                   f'pixels_per_unit = {64 * scale:g}\nfilter = "smooth"\n\n[frames]\n' + '\n'.join(frames) + '\n\n[pivots]\n' + '\n'.join(pivots) + '\n')


if __name__ == '__main__':
    main(sys.argv[1])
