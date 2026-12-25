"""What is behind a level: `python3 backdrop.py PACK OUT`. For each land one picture with the parts `near`, `middle` and
`far`, and one with two kinds of clouds. Each part goes on to the right without a seam and ends below in one colour.
"""
import os
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from shapes import picture, read  # noqa: E402

SCALE = 4.      # Pixels for each unit of the drawings: a part is 1024 pixels wide.
HEAD = """\
# {about} Each part is 1024 pixels wide, goes on at its sides, and has the colour of its lower end below it.
pixels_per_unit = 102.4
filter = "smooth"
pivot = [0.5, 0]

[frames]
"""


def beyond(part):
    """An edge along the side of the drawing goes over it, so that no line shows where two copies meet."""
    out = []
    for a, b in zip(part, np.roll(part, -1, 0)):
        out.append(a)
        for side, by in ((0., -8.), (256., 8.)):
            if abs(a[0] - side) < .02 and abs(b[0] - side) < .02:
                out += [a + (by, 0), b + (by, 0)]
    return np.array(out)


def layer(source, file, wanted):
    shapes = [s for i, s in enumerate(read(f'{source}/Vector/Backgrounds/background_{file}.svg')) if i in wanted]
    for shape in shapes:
        shape['parts'] = [beyond(p) for p in shape['parts']]
    top = int(min(p[:, 1].min() for s in shapes for p in s['parts'])) - 1
    return picture(shapes, (0, top, 256, 236 - top), SCALE, 4, shapes[0]['fill'][:3])


def main(source, out):
    lands = {
        # The numbers are those of the shapes in the drawings.
        'hills': ('Green hills.', 'color_hills', 'fade_hills'),
        'trees': ('Hills with trees.', 'color_trees', 'fade_trees'),
        'desert': ('A desert with cactuses.', 'color_desert', 'fade_desert'),
        'mushrooms': ('Red earth with great mushrooms.', 'color_mushrooms', 'fade_mushrooms'),
    }
    pale, sky, white = (0xDD, 0xEF, 0xFF), (0xC3, 0xE3, 0xFF), (255, 255, 255)
    for name, (about, near, middle) in lands.items():
        colour = read(f'{source}/Vector/Backgrounds/background_{near}.svg')
        fade = read(f'{source}/Vector/Backgrounds/background_{middle}.svg')
        parts = {
            'near': layer(source, near, [i for i, s in enumerate(colour) if s['fill'] not in (pale, sky, white)]),
            'middle': layer(source, middle, [i for i, s in enumerate(fade) if s['fill'] == sky]),
            'far': layer(source, middle, [i for i, s in enumerate(fade) if s['fill'] == pale]),
        }
        save(f'{out}/{name}', about, parts)
    parts = {'near': layer(source, 'clouds', [2]), 'far': layer(source, 'clouds', [1])}
    save(f'{out}/clouds', 'Clouds, white and pale.', parts)


def save(file, about, parts):
    high = sum(p.height for p in parts.values())
    whole = Image.new('RGBA', (1024, high))
    y, lines = 0, []
    for name, part in parts.items():
        whole.paste(part, (0, y))
        lines.append(f'{name} = [0, {y}, {part.width}, {part.height}]')
        y += part.height
    whole.save(file + '.webp', lossless=True, quality=100, method=6)
    with open(file + '.toml', 'w') as text:
        text.write(HEAD.format(about=about) + '\n'.join(lines) + '\n')
    print(os.path.basename(file), whole.size, os.path.getsize(file + '.webp'))


if __name__ == '__main__':
    main(*sys.argv[1:3])
