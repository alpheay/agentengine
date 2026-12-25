"""Cursors in one picture, and the file with their places and their tips: `python3 cursors.py SMOOTH PIXEL OUT`. SMOOTH is
Kenney's Cursor Pack, and PIXEL the same signs as pixel art, from his Cursor Pixel Pack.
"""
import os
import sys

import numpy as np
from PIL import Image, ImageFilter

SIDE = 72                        # Pixels of one: 64 of the pack and room for its shadow.
WIDE = 10                        # So many beside each other.
# The name: that in the first pack, the how manieth it is in the second, from 0, and where it points: `corner` is the upper left end, `top`
# the uppermost, `middle` the middle, and `lens` that of a magnifying glass.
TAKEN = {
    'arrow': ('pointer_c_shaded', 174, 'corner'), 'hand': ('hand_point', 116, 'top'),
    'grab': ('hand_closed', 118, 'middle'), 'open': ('hand_open', 117, 'middle'),
    'text': ('bracket_b_vertical', 123, 'middle'), 'wait': ('busy_circle_fade', 14, 'middle'),
    'busy': ('busy_hourglass_outline', 11, 'middle'), 'help': ('cursor_help', 143, 'corner'),
    'menu': ('cursor_menu', 140, 'corner'), 'copy': ('cursor_copy', 141, 'corner'),
    'forbidden': ('disabled', 15, 'middle'), 'question': ('mark_question', 154, 'middle'),
    'exclamation': ('mark_exclamation', 156, 'middle'), 'talk': ('message_dots_round', 51, 'middle'),
    'look': ('look_c', 33, 'middle'), 'sword': ('tool_sword_a', 97, 'corner'), 'axe': ('tool_axe', 102, 'corner'),
    'bow': ('tool_bow', 108, 'middle'), 'hammer': ('tool_hammer', 112, 'corner'),
    'pickaxe': ('tool_pickaxe', 99, 'corner'), 'shovel': ('tool_shovel', 100, 'corner'),
    'hoe': ('tool_hoe', 113, 'corner'), 'wand': ('tool_wand', 110, 'corner'), 'torch': ('tool_torch', 115, 'corner'),
    'bomb': ('tool_bomb', 109, 'middle'), 'wrench': ('tool_wrench', 114, 'corner'),
    'water': ('tool_watering_can', 111, 'middle'), 'boot': ('boot', 96, 'middle'), 'steps': ('steps', 77, 'middle'),
    'gauntlet': ('gauntlet_point', 151, 'corner'), 'gauntlet-open': ('gauntlet_open', 150, 'corner'),
    'move': ('resize_a_cross', 5, 'middle'), 'size-x': ('resize_a_horizontal', 1, 'middle'),
    'size-y': ('resize_a_vertical', 0, 'middle'), 'size-up': ('resize_a_diagonal', 2, 'middle'),
    'size-down': ('resize_a_diagonal_mirror', 3, 'middle'), 'turn-left': ('rotate_ccw', 179, 'middle'),
    'turn-right': ('rotate_cw', 178, 'middle'), 'target': ('target_a', 56, 'middle'),
    'aim': ('target_round_b', 55, 'middle'), 'cross': ('line_cross', 105, 'middle'), 'dot': ('dot_small', 172, 'middle'),
    'zoom': ('zoom', 6, 'lens'), 'zoom-in': ('zoom_in', 7, 'lens'), 'zoom-out': ('zoom_out', 8, 'lens'),
    'door': ('door', 34, 'middle'), 'enter': ('door_enter', 35, 'middle'), 'leave': ('door_exit', 36, 'middle'),
    'stairs-up': ('stairs_up', 38, 'middle'), 'stairs-down': ('stairs_down', 58, 'middle'),
    'lock': ('lock', 19, 'middle'), 'unlock': ('lock_unlocked', 39, 'middle'), 'pencil': ('drawing_pencil', 127, 'corner'),
    'brush': ('drawing_brush', 131, 'corner'), 'bucket': ('drawing_bucket', 133, 'middle'),
    'eraser': ('drawing_eraser', 129, 'corner'), 'picker': ('drawing_picker', 126, 'corner'),
}
TURNS = {'wait': 1}


def tip(picture, where):
    if where == 'lens':
        return round(picture.width * 0.44), round(picture.height * 0.44)
    ys, xs = np.nonzero(np.asarray(picture)[..., 3] > 128)
    if where == 'corner':
        i = np.argmin(xs + ys)
        return int(xs[i]), int(ys[i])
    if where == 'top':
        return int(round(xs[ys == ys.min()].mean())), int(ys.min())
    return int(round((xs.min() + xs.max()) / 2)), int(round((ys.min() + ys.max()) / 2))


def shaded(picture):
    """With a soft shadow, so that it is above everything."""
    cell = Image.new('RGBA', (SIDE, SIDE))
    cell.paste(picture, (4, 2))
    alpha = cell.getchannel('A')
    dark = Image.new('L', cell.size)
    dark.paste(alpha, (0, 3))
    dark = dark.filter(ImageFilter.GaussianBlur(1.6)).point(lambda v: round(v * 0.38))
    under = Image.merge('RGBA', [Image.new('L', cell.size)] * 3 + [dark])
    return Image.alpha_composite(under, cell)


def write(out, name, words, cells):
    rows = -(-len(cells) // WIDE)
    sheet = Image.new('RGBA', (WIDE * SIDE, rows * SIDE))
    lines = []
    for i, (own, (cell, at)) in enumerate(cells.items()):
        x, y = i % WIDE * SIDE, i // WIDE * SIDE
        sheet.paste(cell, (x, y))
        turns = f', turns = {TURNS[own]}' if own in TURNS else ''
        lines.append(f'{own} = {{ at = [{x}, {y}, {SIDE}, {SIDE}], tip = [{at[0]}, {at[1]}]{turns} }}\n')
    pixels = np.asarray(sheet).copy()
    pixels[pixels[..., 3] == 0] = 0
    path = os.path.join(out, 'sprites', name + '.webp')
    Image.fromarray(pixels).save(path, lossless=True, quality=100, method=6)
    with open(os.path.join(out, 'ui', name + '.toml'), 'w') as file:
        file.write(f'# {words} `tip` is the pixel that points, counted from the corner of `at`.\n'
                   '# Written by art/cursors.py. A line can have a `tint = "#ff8a7a"` too.\n'
                   f'image = "sprites/{name}.webp"\n'
                   'density = 2                      # Pixels of the picture for one of the interface. With 1.5 all are larger.\n\n'
                   '[shapes]\n' + ''.join(lines))
    print(name, len(cells), sheet.size, os.path.getsize(path))


def main(smooth, pixel, out):
    for folder in ('sprites', 'ui'):
        os.makedirs(os.path.join(out, folder), exist_ok=True)
    # The numbers of the files have gaps, so they are counted.
    tiles = sorted(name for name in os.listdir(os.path.join(pixel, 'Tiles')) if name.endswith('.png'))
    one, two = {}, {}
    for name, (own, number, where) in TAKEN.items():
        picture = Image.open(os.path.join(smooth, 'PNG/Outline/Double', own + '.png')).convert('RGBA')
        cell = shaded(picture)
        x, y = tip(picture, where)
        one[name] = cell, (x + 4, y + 2)
        picture = Image.open(os.path.join(pixel, 'Tiles', tiles[number])).convert('RGBA')
        x, y = tip(picture, where)
        picture = picture.resize((64, 64), Image.NEAREST)
        cell = Image.new('RGBA', (SIDE, SIDE))
        cell.paste(picture, (4, 4))
        two[name] = cell, (x * 4 + 6, y * 4 + 6)
    write(out, 'cursors', 'Smooth cursors.', one)
    write(out, 'cursors-pixel', 'Cursors as pixel art.', two)


main(*sys.argv[1:4])
