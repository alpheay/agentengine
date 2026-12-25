"""Pictures of keys, mice and gamepads for hints: `python3 prompts.py PACK OUT`. PACK is Kenney's Input Prompts, white
signs with holes. Here they get ink in the holes, an edge around them and a lower side, so they are easy to read on any
ground and look like something to press. Signs of makers stay out.
"""
import os
import sys

import numpy as np
from PIL import Image, ImageDraw

SIDE = 128                       # Pixels of one, as in the pack.
WIDE = 13                        # So many beside each other.
INK = (31, 36, 51)
RED, HIGH = (230, 46, 66), (255, 122, 61)
DEEP, EDGE, GAP = 7, 5, 7        # The lower side, the edge, and half of what is a gap, in pixels.
ROOM = 16                        # Around a sign while it is made.

KEYS = 'Keyboard & Mouse/Double/'
LETTERS = 'Xbox Series/Double/xbox_'
SHAPES = 'PlayStation Series/Double/playstation'
SWAPPED = 'Nintendo Switch/Double/switch_'


def taken():
    """The names here, and those of the pack."""
    at = {f'key-{sign}': KEYS + f'keyboard_{sign}' for sign in 'abcdefghijklmnopqrstuvwxyz0123456789'}
    at.update({f'key-f{n}': KEYS + f'keyboard_f{n}' for n in range(1, 13)})
    at.update({f'key-{way}': KEYS + f'keyboard_arrow_{way}' for way in ('up', 'down', 'left', 'right')})
    for name, own in {
        'arrows': 'arrows', 'arrows-x': 'arrows_horizontal', 'arrows-y': 'arrows_vertical', 'space': 'space',
        'enter': 'enter', 'kp-enter': 'numpad_enter', 'escape': 'escape', 'tab': 'tab', 'shift': 'shift', 'ctrl': 'ctrl',
        'alt': 'alt', 'option': 'option', 'command': 'command', 'backspace': 'backspace', 'delete': 'delete',
        'insert': 'insert', 'home': 'home', 'end': 'end', 'pageup': 'page_up', 'pagedown': 'page_down',
        'capslock': 'capslock', 'print': 'printscreen', 'pause': 'pause', 'any': 'any', 'comma': 'comma',
        'period': 'period', 'slash': 'slash_forward', 'backslash': 'slash_back', 'minus': 'minus', 'plus': 'plus',
        'equal': 'equals', 'semicolon': 'semicolon', 'apostrophe': 'apostrophe', 'bracketleft': 'bracket_open',
        'bracketright': 'bracket_close', 'asterisk': 'asterisk', 'less': 'bracket_less',
    }.items():
        at[f'key-{name}'] = KEYS + f'keyboard_{own}'
    for name, own in {
        'mouse': 'mouse', 'mouse-left': 'mouse_left', 'mouse-right': 'mouse_right', 'mouse-middle': 'mouse_scroll',
        'mouse-back': 'mouse_side_back', 'mouse-forward': 'mouse_side_forward', 'mouse-wheel': 'mouse_scroll_vertical',
        'mouse-wheel-up': 'mouse_scroll_up', 'mouse-wheel-down': 'mouse_scroll_down', 'mouse-move': 'mouse_move',
        'mouse-move-x': 'mouse_horizontal', 'mouse-move-y': 'mouse_vertical',
    }.items():
        at[name] = KEYS + own
    for name, own in {
        'a': 'button_color_a', 'b': 'button_color_b', 'x': 'button_color_x', 'y': 'button_color_y', 'lb': 'lb',
        'rb': 'rb', 'lt': 'lt', 'rt': 'rt', 'ls': 'ls', 'rs': 'rs', 'view': 'button_view', 'menu': 'button_menu',
    }.items():
        at[f'pad-{name}'] = LETTERS + own
    for name, own in {
        'cross': '_button_color_cross', 'circle': '_button_color_circle', 'square': '_button_color_square',
        'triangle': '_button_color_triangle', 'l1': '_trigger_l1', 'r1': '_trigger_r1', 'l2': '_trigger_l2',
        'r2': '_trigger_r2', 'l3': '_button_l3', 'r3': '_button_r3',
    }.items():
        at[f'pad-{name}'] = SHAPES + own
    for name, own in {
        'a-white': 'button_a', 'b-white': 'button_b', 'x-white': 'button_x', 'y-white': 'button_y', 'l': 'button_l',
        'r': 'button_r', 'zl': 'button_zl', 'zr': 'button_zr', 'minus': 'button_minus', 'plus': 'button_plus',
        'south': 'buttons_down', 'east': 'buttons_right', 'west': 'buttons_left', 'north': 'buttons_up',
    }.items():
        at[f'pad-{name}'] = SWAPPED + own
    ways = {'': '', '-x': '_horizontal', '-y': '_vertical', '-up': '_up', '-down': '_down', '-left': '_left',
            '-right': '_right'}
    for name, own in {'stick-left': 'stick_l', 'stick-right': 'stick_r', 'dpad': 'dpad'}.items():
        at.update({name + way: LETTERS + own + theirs for way, theirs in ways.items()})
    at.update({'stick-left-press': LETTERS + 'stick_l_press', 'stick-right-press': LETTERS + 'stick_r_press'})
    return at


def around(mask, by):
    """The mask, larger by so many pixels on all sides, with round corners and soft edges."""
    out = mask.copy()
    size = int(np.ceil(by))
    for y in range(-size, size + 1):
        for x in range(-size, size + 1):
            weight = np.clip(by + 0.5 - np.hypot(x, y), 0, 1)
            if weight:
                out = np.maximum(out, np.roll(mask, (y, x), (0, 1)) * weight)
    return out


def filled(alpha, gaps):
    """With all holes closed: what can be reached from the corner is outside."""
    walls = Image.fromarray(np.where(alpha > 0.5, 0, 255).astype(np.uint8)).copy()
    ImageDraw.floodfill(walls, (0, 0), 128)
    outside = np.asarray(walls) == 128
    # The soft pixels at the outer edge keep what they have.
    near = around(outside.astype(float), 1.5) > 0
    solid = np.where(near, alpha, 1.0)
    # And the narrow gaps between two parts, such as those of a mouse.
    return np.maximum(solid, 1 - around(1 - around(solid, GAP), GAP)) if gaps else solid


def sign(image, gaps=False):
    own = np.pad(np.asarray(image.convert('RGBA')).astype(float) / 255, ((ROOM, ROOM), (ROOM, ROOM), (0, 0)))
    colour, alpha = own[..., :3].copy(), own[..., 3]
    red = np.abs(colour - np.array(RED) / 255).max(-1) < 0.12
    colour[red] = np.array(HIGH) / 255
    body = filled(alpha, gaps)
    # The colour of the sign without its glyph: that of the nearest pixel above, for the lower side.
    ink = np.array(INK) / 255
    face = np.where(alpha[..., None] > 0.5, colour, 0)
    low, lowest = face.copy(), body.copy()
    for _ in range(DEEP):
        moved, moved_body = np.roll(low, 1, 0), np.roll(lowest, 1, 0)
        low = np.where((alpha[..., None] > 0.5), face, moved)
        lowest = np.maximum(lowest, moved_body)
    side = low * np.array([0.68, 0.70, 0.78])
    edge = around(lowest, EDGE)
    out = np.empty_like(own)
    # From below: the edge, the side, the ink of the holes, the sign.
    rgb = np.broadcast_to(ink, colour.shape).copy()
    known = (low.sum(-1) > 0)[..., None]
    rgb = np.where(known, rgb * (1 - lowest[..., None]) + side * lowest[..., None], rgb)
    hole = np.maximum(body - alpha, 0)[..., None]
    rgb = np.where(hole > 0, rgb * (1 - body[..., None]) + ink * body[..., None], rgb)
    rgb = rgb * (1 - alpha[..., None]) + colour * alpha[..., None]
    out[..., :3], out[..., 3] = rgb, edge
    out = out[ROOM:-ROOM, ROOM:-ROOM]
    return Image.fromarray((out.clip(0, 1) * 255).round().astype(np.uint8))


def empty(pack):
    """A key with nothing on it, for a text of the game."""
    key = Image.open(os.path.join(pack, KEYS + 'keyboard_comma.png')).convert('RGBA')
    ImageDraw.Draw(key).rectangle([30, 30, 98, 98], fill=(255, 255, 255, 255))
    return sign(key)


def small(pack, own, wide):
    """The two little buttons beside the touchpad are hard to know by their shape, so their marks lie on a round one."""
    mark = Image.open(os.path.join(pack, f'{SHAPES}5_button_{own}.png')).convert('RGBA').crop((24, 8, 104, 48))
    mark = mark.crop(mark.getbbox())
    mark = mark.resize((wide, round(mark.height * wide / mark.width)), Image.LANCZOS)
    disc = Image.new('L', (SIDE * 4, SIDE * 4), 0)
    ImageDraw.Draw(disc).ellipse([64, 64, 447, 447], fill=255)
    disc = np.asarray(disc.resize((SIDE, SIDE), Image.BOX)).copy()
    x, y = (SIDE - mark.width) // 2, (SIDE - mark.height) // 2
    hole = np.zeros((SIDE, SIDE), int)
    hole[y:y + mark.height, x:x + mark.width] = np.asarray(mark)[..., 3]
    white = np.full((SIDE, SIDE, 4), 255, np.uint8)
    white[..., 3] = np.minimum(disc, 255 - hole)
    return sign(Image.fromarray(white))


def main(pack, out):
    signs = {'key': empty(pack), 'pad-create': small(pack, 'create', 56), 'pad-options': small(pack, 'options', 42)}
    for name, file in taken().items():
        has_gaps = name.startswith(('mouse', 'stick'))
        signs[name] = sign(Image.open(os.path.join(pack, file + '.png')), has_gaps)
    rows = -(-len(signs) // WIDE)
    sheet = Image.new('RGBA', (WIDE * SIDE, rows * SIDE))
    for i, picture in enumerate(signs.values()):
        sheet.paste(picture, (i % WIDE * SIDE, i // WIDE * SIDE))
    pixels = np.asarray(sheet).copy()
    pixels[pixels[..., 3] == 0] = 0
    os.makedirs(out, exist_ok=True)
    Image.fromarray(pixels).save(os.path.join(out, 'prompts.webp'), lossless=True, quality=100, method=6)
    with open(os.path.join(out, 'prompts.toml'), 'w') as file:
        file.write('# Keys, mice and gamepads, each 128 x 128 pixels, for `sprite = { image = "sprites/prompts.webp", frame = '
                   '"key-e" }`.\n# Written by art/prompts.py.\npixels_per_unit = 128\nfilter = "smooth"\n\n[frames]\n')
        for i, name in enumerate(signs):
            file.write(f'{name} = [{i % WIDE * SIDE}, {i // WIDE * SIDE}, {SIDE}, {SIDE}]\n')
    print(len(signs), sheet.size, os.path.getsize(os.path.join(out, 'prompts.webp')))


main(*sys.argv[1:3])
