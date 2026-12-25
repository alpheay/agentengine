"""Ground that finds its edges: `python3 ground.py PACK OUT`. One picture for each material, and one text for them all.

47 tiles come out of the 16 that the pack has by their sides, with the inner corners drawn here. After them are the ledge
and the slopes, which also exist to the other side.
"""
import os
import sys

from PIL import Image, ImageDraw, ImageOps

LINE = (0x35, 0x35, 0x41, 255)
SIDE = 128
ACROSS = 8
# By up 1, right 2, down 4, left 8.
SIDES = ['block', 'vertical_bottom', 'horizontal_left', 'block_bottom_left', 'vertical_top', 'vertical_middle',
         'block_top_left', 'block_left', 'horizontal_right', 'block_bottom_right', 'horizontal_middle', 'block_bottom',
         'block_top_right', 'block_right', 'block_top', 'block_center']
UP, UP_RIGHT, RIGHT, DOWN_RIGHT, DOWN, DOWN_LEFT, LEFT, UP_LEFT = (1 << k for k in range(8))
# How far the grass or the snow of a neighbour hangs down, in pixels.
DEEP = {'grass': 62, 'dirt': 62, 'sand': 62, 'snow': 62, 'stone': 62, 'purple': 62}
HEAD = """\
# {name} for platformers, 128 pixels for each tile. `ground` finds its edges and corners, `ledge` its ends.
# Slopes: `up` and `down` rise and fall by a tile, and `up-foot` or `down-foot` is the tile below. `up-long-a`, `up-long-b`
# and `down-long-a`, `down-long-b` need two tiles for that, from left to right, with `up-long-foot` or
# `down-long-foot` below the lower one.
pixels_per_unit = 128
filter = "smooth"
grid = {{ size = [128, 128] }}

terrains.ground = {{ kind = "blob", tiles = "0-46", tags = ["solid"], joins = [{joins}] }}
terrains.ledge = {{ kind = "row", tiles = "47-50", tags = ["solid"] }}
"""
SLOPES = [
    # name, picture, mirrored, height at the left and the right
    ('down', 'ramp_short_b', False, (1, 0)), ('down-foot', 'ramp_short_a', False, None),
    ('down-long-a', 'ramp_long_a', False, (1, 0.5)), ('down-long-b', 'ramp_long_b', False, (0.5, 0)),
    ('down-long-foot', 'ramp_long_c', False, None),
    ('up', 'ramp_short_b', True, (0, 1)), ('up-foot', 'ramp_short_a', True, None),
    ('up-long-a', 'ramp_long_b', True, (0, 0.5)), ('up-long-b', 'ramp_long_a', True, (0.5, 1)),
    ('up-long-foot', 'ramp_long_c', True, None),
]


def blob(tile, sums, deep):
    """The tile for its sides, with the corners where a neighbour is missing between two that are there."""
    sides = sum(bit for bit, here in ((1, UP), (2, RIGHT), (4, DOWN), (8, LEFT)) if sums & here)
    picture = tile(SIDES[sides]).copy()
    pen = ImageDraw.Draw(picture)
    for here, one, other, x, y in ((UP_LEFT, UP, LEFT, 0, 0), (UP_RIGHT, UP, RIGHT, SIDE - 8, 0),
                                   (DOWN_LEFT, DOWN, LEFT, 0, SIDE - 8), (DOWN_RIGHT, DOWN, RIGHT, SIDE - 8, SIDE - 8)):
        if sums & one and sums & other and not sums & here:
            pen.rectangle([x, y, x + 7, y + 7], fill=LINE)
            if y == 0:
                # The line goes on, so that the grass of the lower neighbour has an end.
                big = Image.new('L', (8 * 8, deep * 8), 0)
                ImageDraw.Draw(big).rounded_rectangle([0, -64, 63, deep * 8 - 1], 32, fill=255)
                big = big.resize((8, deep), Image.BOX)
                picture.paste(LINE, (x, 0), big)
    return picture


def main(source, out):
    sums = [s for s in range(256) if all(
        s & one and s & other or not s & here
        for here, one, other in ((UP_RIGHT, UP, RIGHT), (DOWN_RIGHT, DOWN, RIGHT), (DOWN_LEFT, DOWN, LEFT), (UP_LEFT, UP, LEFT)))]
    assert len(sums) == 47
    for name, deep in DEEP.items():
        tile = lambda part: Image.open(f'{source}/Sprites/Tiles/Double/terrain_{name}_{part}.png').convert('RGBA')
        tiles = [blob(tile, s, deep) for s in sums]
        tiles += [tile('cloud' + end) for end in ('', '_left', '_middle', '_right')]
        slopes, lines = [], []
        for slope, part, mirrored, heights in SLOPES:
            if heights:
                slopes.append(f'{len(tiles)} = [{heights[0]}, {heights[1]}]')
            lines.append(f'terrains.{slope} = {{ kind = "one", tiles = [{len(tiles)}]'
                         + (', tags = ["solid"]' if heights is None else '') + ' }')
            picture = tile(part)
            tiles.append(ImageOps.mirror(picture) if mirrored else picture)
        rows = (len(tiles) + ACROSS - 1) // ACROSS
        whole = Image.new('RGBA', (ACROSS * SIDE, rows * SIDE), LINE[:3] + (0,))
        for i, picture in enumerate(tiles):
            whole.paste(picture, (i % ACROSS * SIDE, i // ACROSS * SIDE))
        # Flat colours: without loss it is small, and no tile takes colour from the next.
        whole.save(f'{out}/{name}.webp', lossless=True, quality=100, method=6)
        joins = ', '.join(f'"{slope[0]}"' for slope in SLOPES)
        with open(f'{out}/{name}.toml', 'w') as text:
            text.write(HEAD.format(name=name.capitalize(), joins=joins) + '\n'.join(lines))
            text.write(f'\nslopes = {{ {", ".join(slopes)} }}\n')
        print(name, whole.size, os.path.getsize(f'{out}/{name}.webp'))


if __name__ == '__main__':
    main(*sys.argv[1:3])
