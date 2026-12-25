"""White pictures for rules, cards and tokens: `python3 icons.py PACK OUT`. PACK is Kenney's Board Game Icons. What
it lacks is drawn here in the same way: flat, thick, with round corners.
"""
import math
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

SIZE = 96       # Pixels of one.
WIDE = 10       # So many beside each other.
FINE = 512
# The name here, and that of the pack.
TAKEN = {
    'sword': 'sword', 'shield': 'shield', 'heart': 'suit_hearts', 'heart-broken': 'suit_hearts_broken', 'bow': 'bow',
    'fire': 'fire', 'skull': 'skull', 'potion': 'flask_full', 'potion-half': 'flask_half', 'potion-empty': 'flask_empty',
    'move': 'arrow_cross', 'right': 'arrow_right', 'swap': 'arrow_reserve', 'again': 'arrow_rotate',
    'clockwise': 'arrow_clockwise', 'back': 'arrow_counterclockwise', 'curve': 'arrow_right_curve',
    'crown': 'crown_a', 'crown-round': 'crown_b', 'laurel': 'award', 'book': 'book_closed', 'book-open': 'book_open',
    'camp': 'campfire', 'pouch': 'pouch', 'hourglass': 'hourglass', 'lock': 'lock_closed', 'lock-open': 'lock_open',
    'puzzle': 'puzzle', 'boom': 'exploding', 'dollar': 'dollar', 'flag': 'flag_square', 'pennant': 'flag_triangle',
    'apple': 'resource_apple', 'iron': 'resource_iron', 'log': 'resource_lumber', 'planks': 'resource_planks',
    'wheat': 'resource_wheat', 'wood': 'resource_wood', 'house': 'structure_house', 'church': 'structure_church',
    'farm': 'structure_farm', 'gate': 'structure_gate', 'tower': 'structure_tower', 'wall': 'structure_wall',
    'watchtower': 'structure_watchtower', 'person': 'character', 'pawn': 'pawn', 'pawns': 'pawns', 'hand': 'hand',
    'hand-card': 'hand_card', 'hand-coin': 'hand_token', 'token': 'token', 'tokens': 'tokens_stack',
    'card': 'card', 'card-add': 'card_add', 'card-remove': 'card_remove', 'cards': 'cards_fan', 'deck': 'cards_stack_high',
    'shuffle': 'cards_shuffle', 'draw': 'cards_take', 'discard': 'cards_skull', 'dice': 'dice_3D_detailed',
    'die': 'dice_empty', 'die-1': 'dice_1', 'die-2': 'dice_2', 'die-3': 'dice_3', 'die-4': 'dice_4', 'die-5': 'dice_5',
    'die-6': 'dice_6', 'clubs': 'suit_clubs', 'diamonds': 'suit_diamonds', 'spades': 'suit_spades',
    'king': 'chess_king', 'queen': 'chess_queen', 'rook': 'chess_rook', 'bishop': 'chess_bishop',
    'knight': 'chess_knight', 'hexagon': 'hexagon', 'hexagon-line': 'hexagon_outline', 'notes': 'notepad_write',
}


def polar(count, radii, turn=-90.):
    points = []
    for i in range(count * len(radii)):
        a = math.radians(turn + 360 * i / (count * len(radii)))
        points.append((64 + math.cos(a) * radii[i % len(radii)], 64 + math.sin(a) * radii[i % len(radii)]))
    return points


class Pen:
    """A drawing in the 128 x 128 of the pack. `cut` takes away again."""

    def __init__(self):
        self.image = Image.new('L', (FINE, FINE), 0)
        self.pen = ImageDraw.Draw(self.image)

    def shape(self, points, fill=255):
        self.pen.polygon([(x * 4, y * 4) for x, y in points], fill=fill)
        return self

    def disc(self, x, y, r, fill=255, ry=None):
        ry = ry or r
        self.pen.ellipse([(x - r) * 4, (y - ry) * 4, (x + r) * 4, (y + ry) * 4], fill=fill)
        return self

    def line(self, points, wide, fill=255):
        for (ax, ay), (bx, by) in zip(points, points[1:]):
            far = math.hypot(bx - ax, by - ay) or 1
            nx, ny = -(by - ay) / far * wide / 2, (bx - ax) / far * wide / 2
            self.shape([(ax + nx, ay + ny), (bx + nx, by + ny), (bx - nx, by - ny), (ax - nx, ay - ny)], fill)
        for x, y in points:
            self.disc(x, y, wide / 2, fill)
        return self

    def round(self, by=5):
        """Without sharp corners, neither outer nor inner ones."""
        soft = self.image.filter(ImageFilter.GaussianBlur(by * 4 / 1.6))
        self.image = soft.point(lambda v: 255 if v > 127 else 0)
        self.pen = ImageDraw.Draw(self.image)
        return self


def drawn():
    arc = lambda x, y, r, a, b, n=40: [(x + math.cos(math.radians(a + (b - a) * i / n)) * r,
                                        y + math.sin(math.radians(a + (b - a) * i / n)) * r) for i in range(n + 1)]
    bolt = Pen().shape([(80, 4), (20, 74), (56, 74), (42, 124), (108, 48), (74, 48), (96, 4)]).round(4)
    coin = Pen().disc(64, 64, 56).disc(64, 64, 45, 0).disc(64, 64, 38).shape(polar(4, [22, 13]), 0)
    star = Pen().shape(polar(5, [60, 28])).round(5)
    drop = Pen().disc(64, 80, 38).shape([(64, 6), (97, 62), (31, 62)]).round(5)
    drop.line(arc(64, 80, 24, 95, 165), 8, 0)
    leaf = Pen()
    leaf.shape(arc(30, 26, 84, 0, 72) + arc(98, 98, 84, 180, 252)).round(5).line([(98, 28), (52, 78)], 7, 0)
    leaf.line([(46, 84), (22, 110)], 11)
    snow = Pen()
    for i in range(6):
        a = math.radians(60 * i - 90)
        at = lambda r, by=0.: (64 + math.cos(a + by) * r, 64 + math.sin(a + by) * r)
        snow.line([(64, 64), at(54)], 10).line([at(50, .42), at(31), at(50, -.42)], 9)
    sun = Pen().disc(64, 64, 27)
    for i in range(8):
        a = math.radians(45 * i)
        sun.line([(64 + math.cos(a) * r, 64 + math.sin(a) * r) for r in (42, 54)], 12)
    moon = Pen().disc(60, 64, 52).disc(84, 48, 42, 0).round(4)
    target = Pen().disc(64, 64, 56).disc(64, 64, 43, 0).disc(64, 64, 31).disc(64, 64, 18, 0).disc(64, 64, 9)
    key = Pen().disc(38, 64, 30).disc(38, 64, 14, 0).line([(66, 64), (114, 64)], 14).line([(94, 64), (94, 86)], 12)
    key.line([(112, 64), (112, 82)], 12)
    gem = Pen().shape([(34, 20), (94, 20), (120, 52), (64, 114), (8, 52)]).round(4)
    gem.line([(14, 52), (114, 52)], 6, 0).line([(64, 110), (42, 52), (54, 20)], 6, 0).line([(64, 110), (86, 52), (74, 20)], 6, 0)
    eye = Pen().shape(arc(64, 100, 68, 212, 328) + arc(64, 28, 68, 32, 148)).round(4).disc(64, 64, 24, 0).disc(64, 64, 13)
    axe = Pen().line([(30, 112), (84, 22)], 13)
    axe.shape(arc(70, 56, 50, -72, 40) + [(76, 58), (62, 46), (60, 32)]).round(4)
    wand = Pen().line([(22, 110), (74, 54)], 14).shape([(x * .62 + 50, y * .62 - 4) for x, y in polar(4, [64, 19])]).round(3)
    wand.shape([(x * .24 + 16, y * .24 + 22) for x, y in polar(4, [64, 22])])
    wand.shape([(x * .24 + 90, y * .24 + 82) for x, y in polar(4, [64, 22])])
    scroll = Pen().shape([(30, 20), (98, 20), (98, 104), (30, 104)]).round(3).line([(22, 20), (106, 20)], 20)
    scroll.line([(22, 106), (106, 106)], 20)
    for y in (46, 62, 78):
        scroll.line([(44, y), (84 if y < 78 else 68, y)], 7, 0)
    check = Pen().line([(20, 68), (50, 98), (108, 34)], 20)
    cross = Pen().line([(28, 28), (100, 100)], 20).line([(100, 28), (28, 100)], 20)
    plus = Pen().line([(64, 18), (64, 110)], 22).line([(18, 64), (110, 64)], 22)
    minus = Pen().line([(18, 64), (110, 64)], 22)
    boot = Pen().shape([(34, 10), (80, 10), (78, 54), (104, 66), (118, 86), (118, 116), (74, 116), (64, 106), (56, 116),
                        (28, 116), (36, 60)]).round(6).line([(30, 30), (82, 30)], 6, 0).line([(30, 98), (118, 98)], 6, 0)
    armour = Pen().shape([(36, 14), (48, 26), (80, 26), (92, 14), (122, 32), (110, 62), (96, 56), (94, 114), (34, 114),
                          (32, 56), (18, 62), (6, 32)]).round(4).line([(64, 40), (64, 100)], 6, 0).line([(44, 74), (84, 74)], 6, 0)
    ring = Pen().disc(64, 80, 40).disc(64, 80, 27, 0).shape([(46, 8), (82, 8), (94, 24), (64, 52), (34, 24)]).round(3)
    ring.line([(40, 25), (88, 25)], 5, 0)
    hammer = Pen().line([(26, 114), (74, 44)], 15).shape([(60, 5), (117, 44), (98, 72), (41, 33)]).round(5)
    note = Pen().disc(36, 98, 18, ry=15).disc(94, 86, 18, ry=15).line([(48, 96), (48, 28), (106, 14), (106, 84)], 11)
    note.shape([(44, 24), (110, 8), (110, 32), (44, 48)])
    lines = Pen()
    for y in (30, 64, 98):
        lines.line([(20, y), (108, y)], 16)
    return {'bolt': bolt, 'coin': coin, 'star': star, 'drop': drop, 'leaf': leaf, 'snow': snow, 'sun': sun, 'moon': moon,
            'target': target, 'key': key, 'gem': gem, 'eye': eye, 'axe': axe, 'wand': wand, 'scroll': scroll,
            'check': check, 'cross': cross, 'plus': plus, 'minus': minus, 'boot': boot, 'armour': armour, 'ring': ring,
            'hammer': hammer, 'note': note, 'menu': lines}


def main(source, out):
    inner = SIZE - 4        # Two pixels are left free around each, so that nothing of its neighbour is seen.
    icons = {name: Image.open(f'{source}/PNG/Double (128px)/{file}.png').convert('RGBA').getchannel('A') for name, file in TAKEN.items()}
    icons.update({name: pen.image for name, pen in drawn().items()})
    rows = (len(icons) + WIDE - 1) // WIDE
    seen = Image.new('L', (WIDE * SIZE, rows * SIZE), 0)
    names = []
    for i, (name, image) in enumerate(icons.items()):
        at = (i % WIDE * SIZE, i // WIDE * SIZE)
        seen.paste(image.resize((inner, inner), Image.LANCZOS), (at[0] + 2, at[1] + 2))
        names.append(f'{name} = [{at[0]}, {at[1]}, {SIZE}, {SIZE}]')
    # So many steps are enough for an edge, and the file is half as large.
    seen = seen.point(lambda v: min(255, round(v / 17) * 17))
    white = Image.new('RGBA', seen.size, (255, 255, 255, 0))
    white.putalpha(seen)
    white.save(f'{out}/icons.webp', lossless=True, quality=100, method=6, exact=True)
    with open(f'{out}/icons.toml', 'w') as text:
        text.write('# White pictures for any `tint`, each 96 x 96 pixels: `sprite = { image = "sprites/icons.webp", frame = "sword" }`.\n'
                   'pixels_per_unit = 96\nfilter = "smooth"\n\n[frames]\n' + '\n'.join(names) + '\n')
    print(len(icons), seen.size)


if __name__ == '__main__':
    main(*sys.argv[1:3])
