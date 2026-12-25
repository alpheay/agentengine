"""Repacks a part of Ninja Adventure for the engine: `python3 town.py SOURCE OUT`, with the folder that has `Actor`.

Paths, water and docks lie in the pack as 47 tiles for all neighbours, and are put into the order of the engine. People get a clip for each side, and
those of the ninja have the sword in their picture.
"""
import os
import sys

from PIL import Image, ImageOps

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../pixel-platformer/art'))
from pixel import EDGE, SUMS, Sheet, clear, save  # noqa: E402

T = 16
WHITE = (0xff, 0xff, 0xff)
PEOPLE = {'boy': 'Boy', 'villager': 'Villager', 'girl': 'Villager4', 'farmer': 'Villager3', 'mother': 'Woman', 'princess': 'Princess',
          'old-man': 'OldMan', 'grandpa': 'OldMan2', 'master': 'Master', 'monk': 'Monk', 'noble': 'Noble', 'hunter': 'Hunter',
          'knight': 'Knight', 'samurai': 'Samurai', 'ninja-red': 'NinjaRed'}
MONSTERS = {'bamboo': 'Bamboo', 'racoon': 'Racoon', 'skull': 'Skull', 'spirit': 'Spirit', 'octopus': 'Octopus', 'cyclope': 'Cyclope',
            'mouse': 'Mouse', 'spider': 'SpiderRed', 'bat': 'BlueBat', 'butterfly': 'ButterflyBlue'}
ANIMALS = {'cat': ('CatOrange/SpriteSheet', 22), 'cat-white': ('CatWhite/SpriteSheet', 17), 'dog': ('DogOrange/SpriteSheet', 18),
           'chicken': ('Chicken/SpriteSheetWhite', 16), 'hen': ('Chicken/SpriteSheetBrown', 16), 'cow': ('Cow/SpriteSheetWhiteSide', 24),
           'horse': ('Horse/SpriteSheetBrownSide', 23), 'pig': ('Pig/SpriteSheetPink', 16)}


# Which neighbours each tile of a set has, by the bits of the engine.
LAYOUT = [[28, 124, 112, 16, 20, 116, 92, 80, 84, 221], [31, 255, 241, 17, 23, 247, 223, 209, 215, 119],
          [7, 199, 193, 1, 29, 253, 127, 113, 125, 93, 117], [4, 68, 64, 0, 5, 197, 71, 65, 69, 87, 213],
          [None, None, None, None, 21, 245, 95, 81, 85]]
WATER = ((0x71, 0xdd, 0xee), (0x7b, 0xb8, 0xd4))


class Tiles:
    def __init__(self):
        self.all, self.lines, self.clips, self.moving = [], [], [], []

    def terrain(self, name, kind, pictures, tags=(), joins=(), vary=None):
        """`vary` has the place of a tile, how often it is itself, and what else can be there."""
        first = len(self.all)
        self.all.extend(pictures)
        more = (f', tags = {list(tags)}' if tags else '') + (f', joins = {list(joins)}' if joins else '')
        if vary:
            place, often, others = vary
            more += f', vary = {{ {first + place} = {[first + place] * often + list(range(len(self.all), len(self.all) + len(others)))} }}'
            self.all.extend(others)
        numbers = f'"{first}-{first + len(pictures) - 1}"' if len(pictures) > 1 else f'[{first}]'
        self.lines.append(f'terrains.{name} = {{ kind = "{kind}", tiles = {numbers}{more} }}'.replace("'", '"'))
        return first

    def move(self, tile, name, later, fps):
        """A tile that goes on with other pictures."""
        first = len(self.all)
        self.all.extend(later)
        self.clips.append(f'clips.{name} = {{ frames = {[tile] + list(range(first, len(self.all)))}, fps = {fps} }}')
        self.moving.append(f'{tile} = "{name}"')

    def save(self, file, about, across=24):
        whole = Image.new('RGBA', (across * T, (len(self.all) + across - 1) // across * T), EDGE + (0,))
        for i, tile in enumerate(self.all):
            whole.paste(clear(tile), (i % across * T, i // across * T))
        save(whole, file)
        with open(file + '.toml', 'w') as text:
            text.write(about + 'pixels_per_unit = 16\ngrid = { size = [16, 16] }\n' + '\n'.join(self.lines) + '\n\n'
                       + '\n'.join(self.clips) + '\n\n[moving]\n' + '\n'.join(self.moving) + '\n')


def at(image, x, y, wide=1, high=1):
    return image.crop((round(x * T), round(y * T), round((x + wide) * T), round((y + high) * T)))


def blob(image, x, y):
    found = {s: at(image, x + u, y + v) for v, row in reversed(list(enumerate(LAYOUT))) for u, s in enumerate(row) if s is not None}
    return [found[s] for s in SUMS]


def tiles(folder, out):
    floor, water, house, nature = (Image.open(f'{folder}/Backgrounds/Tilesets/Tileset{n}.png').convert('RGBA')
                                   for n in ('Floor', 'Water', 'House', 'Nature'))
    whole = SUMS.index(255)
    t = Tiles()
    for name, path, (x, y), (px, py) in (
            ('grass', 'path', (0, 12), (0, 7)), ('meadow', 'path-meadow', (11, 12), (11, 7)),
            ('sand', 'path-sand', (0, 5), (0, 0)), ('snow', 'path-snow', (0, 19), (0, 14))):
        t.terrain(name, 'one', [at(floor, x, y)], vary=(0, 14, [at(floor, x + k, y) for k in range(1, 5)]))
        t.terrain(path, 'blob', blob(floor, px, py), ['path'], vary=(whole, 9, [at(floor, px, py + 4), at(floor, px + 1, py + 4)]))
    ripples = Image.open(f'{folder}/Backgrounds/Animated/Water Ripples/SpriteSheet16x16.png').convert('RGBA')
    ripples = [at(ripples, i, 0) for i in range(4)]
    for name, x, y in (('water', 0, 6), ('sea', 0, 0)):
        pictures = blob(water, x, y)
        first = t.terrain(name, 'blob', pictures, ['water', 'solid'], ['dock'], vary=(
            whole, 12, [ripples[0], ripples[0].transpose(Image.FLIP_LEFT_RIGHT), at(water, 11, 1), at(water, 11, 3), at(water, 11, 4)]))
        t.move(first + 47, f'{name}-ripples', ripples[1:], 5)
        t.move(first + 48, f'{name}-ripples-b', [r.transpose(Image.FLIP_LEFT_RIGHT) for r in ripples[1:]], 4)
    t.terrain('dock', 'blob', blob(water, 0, 12), ['dock'])
    # Two rows of seven, by 1 for up, 2 for right, 4 for down and 8 for left. An end that goes up or down is as in the middle.
    order = [6, 12, 2, 5, 7, 14, 0, 3, 9, 8, 10, 11, 13, 15]
    for name, y in (('fence', 6), ('palisade', 4), ('wall', 8)):
        found = {s: at(house, 8 + i % 7, y + i // 7) for i, s in enumerate(order)}
        found[1] = found[4] = found[5]
        t.terrain(name, 'sides', [found[s] for s in range(16)], ['solid'])
    # Small things on the ground, for a second layer.
    for name, image, x, y in (
            ('tuft', nature, 5, 10), ('tuft-2', nature, 9, 10), ('fern', nature, 5, 11), ('bush', nature, 1, 10), ('bush-2', nature, 0, 10),
            ('sunflower', nature, 0, 11), ('clover', nature, 2, 11), ('poppy', nature, 3, 11), ('reed', nature, 7, 11),
            ('stones', nature, 16, 18), ('stones-2', nature, 15, 18), ('stones-3', nature, 18, 18)):
        t.terrain(name, 'one', [at(image, x, y)])
    daisy = Image.open(f'{folder}/Backgrounds/Animated/Plant/SpriteSheet16x16.png').convert('RGBA')
    t.move(t.terrain('daisy', 'one', [at(daisy, 0, 0)]), 'daisy', [at(daisy, i, 0) for i in range(1, 4)], 4)
    t.save(out + '/tiles', '''\
# Tiles of 16 pixels, seen from above at a slant. Four lands with ways that find their edges: `grass` with `path`, `meadow`
# (dark grass) with `path-meadow`, `sand` with `path-sand` and `snow` with `path-snow`. `water` lies in grass and `sea` in sand.
# `dock` is made of planks. `fence`, `palisade` and `wall` join their neighbours. Plants and stones are for a second layer.
''')


def flash(picture):
    """All of it lights up for a moment, when it is hit."""
    out = Image.new('RGBA', picture.size, WHITE + (0,))
    out.paste(Image.new('RGBA', picture.size, WHITE + (255,)), (0, 0), clear(picture).getchannel('A'))
    return out


def breath(picture, foot):
    """The same, with the head one pixel lower."""
    low = Image.new('RGBA', picture.size)
    low.paste(picture.crop((0, foot, picture.width, picture.height)), (0, foot))
    low.alpha_composite(picture.crop((0, 0, picture.width, foot - 1)), (0, 1))
    return low


SIDES = (('down', 0), ('up', 1), ('side', 3))


def smoke(folder, sheet, middle):
    picture = Image.open(f'{folder}/FX/Smoke/Smoke/SpriteSheet.png').convert('RGBA')
    for i in range(6):
        sheet.add(f'smoke-{i}', at(picture, i * 2, 0, 2, 2), (16, 16 + middle))
    sheet.pictures['none'] = Image.new('RGBA', (1, 1), EDGE + (0,))
    return [f'smoke-{i}' for i in range(6)] + ['none']


def people(folder, out):
    for name, theirs in PEOPLE.items():
        image = Image.open(f'{folder}/Actor/Character/{theirs}/SpriteSheet.png').convert('RGBA')
        sheet, feet = Sheet(128), (8, 16)
        lying, held = at(image, 0, 6), at(image, 1, 6)
        sheet.add('lying', lying, (8, 15))
        sheet.add('cheer', held, feet)
        for side, x in SIDES:
            for i in range(4):
                sheet.add(f'step-{side}-{i}', at(image, x, i), feet)
            sheet.add(f'breath-{side}', breath(at(image, x, 0), 11), feet)
            sheet.add(f'blow-{side}', at(image, x, 4), feet)
            sheet.add(f'leap-{side}', at(image, x, 5), feet)
            sheet.add(f'white-{side}', flash(at(image, x, 0)), feet)
            steps = [f'step-{side}-{i}' for i in range(4)]
            sheet.clip(f'idle-{side}', [steps[0], f'breath-{side}'], 1.6)
            sheet.clip(f'walk-{side}', steps, 7, more=', events = { 1 = "footstep", 3 = "footstep" }')
            sheet.clip(f'run-{side}', steps, 11, more=', events = { 1 = "footstep", 3 = "footstep" }')
            sheet.clip(f'jump-{side}', [f'leap-{side}'], 5, 'once')
            sheet.clip(f'strike-{side}', [f'leap-{side}', f'blow-{side}', f'blow-{side}', f'blow-{side}', steps[0]], 14, 'once',
                       ', events = { 1 = "hit", 4 = "cancel" }')
            sheet.clip(f'hurt-{side}', [f'white-{side}', f'leap-{side}', f'leap-{side}'], 12, 'once')
            sheet.clip(f'die-{side}', [f'white-{side}', f'leap-{side}', 'lying'], 9, 'once')
        sheet.clip('cheer', ['cheer', 'cheer', 'breath-down', 'step-down-0'], 5)
        sheet.save(f'{out}/{name}', '''\
# One unit high. Its clips are there for three sides, such as `walk-down`, `walk-up` and `walk-side`, which is to the right,
# and `walks = { faces = "four" }` of `move/flat-top-down` chooses them. The origin is the ground between the feet.
''')


def ninjas(folder, out):
    blade = Image.open(f'{folder}/Actor/CharacterAnimated/Weapon/Katana.png').convert('RGBA')
    for name, theirs in (('ninja', 'NinjaBlue'), ('ninja-green', 'NinjaGreen')):
        sheet = Sheet(256)
        frames = {}
        for part in ('Idle', 'Walk', 'Attack', 'Hit', 'Dead', 'Roll', 'Push', 'Item', 'Pickup', 'Swim', 'Climb', 'Jump'):
            image = Image.open(f'{folder}/Actor/CharacterAnimated/{theirs}/Separate/{part}.png').convert('RGBA')
            for x in range(image.width // 32):
                for y in range(image.height // 32):
                    frame, feet = at(image, x * 2, y * 2, 2, 2), (16, 25)
                    if part == 'Attack':
                        # With the sword, before or behind the figure as it looks.
                        whole, sword = Image.new('RGBA', (64, 64)), at(blade, x * 4, y * 4, 4, 4)
                        for picture, place in ((sword, (0, 0)), (frame, (16, 16)))[::-1 if x != 1 else 1]:
                            whole.alpha_composite(picture, place)
                        frame, feet = whole, (32, 41)
                    called = f'{part.lower()}-{x}-{y}'
                    sheet.add(called, frame, feet)
                    frames.setdefault((part, x), []).append(called)
                    if part == 'Hit':
                        sheet.add(f'white-{x}', flash(frame), feet)
        for side, x in SIDES:
            get = lambda part: frames[part, x]
            sheet.clip(f'idle-{side}', get('Idle'), 5)
            sheet.clip(f'walk-{side}', get('Walk'), 8, more=', events = { 1 = "footstep", 3 = "footstep" }')
            sheet.clip(f'run-{side}', get('Walk'), 13, more=', events = { 1 = "footstep", 3 = "footstep" }')
            sheet.clip(f'strike-{side}', [get('Attack')[0]] * 2 + [get('Attack')[1]] * 2 + [get('Attack')[2]] * 2 + [get('Attack')[3]], 24, 'once',
                       ', events = { 1 = "swing", 2 = "hit", 5 = "cancel" }')
            sheet.clip(f'dash-{side}', get('Roll'), 14)
            sheet.clip(f'push-{side}', get('Push'), 7)
            sheet.clip(f'jump-{side}', get('Jump'), 10, 'once')
            sheet.clip(f'swim-{side}', get('Swim'), 6)
            sheet.clip(f'hurt-{side}', [f'white-{x}', get('Hit')[0], get('Hit')[1]], 12, 'once')
            sheet.clip(f'die-{side}', [f'white-{x}', get('Hit')[1], *frames['Dead', 0]], 10, 'once')
        sheet.clip('climb', frames['Climb', 0], 7)
        sheet.clip('cheer', [frames['Item', 0][0]] + [frames['Item', 0][1]] * 5, 6, 'once')
        sheet.clip('take', frames['Pickup', 0], 5, 'once')
        sheet.save(f'{out}/{name}', '''\
# One unit high, with a sword in its strike. Its clips are there for three sides, such as `walk-down`, `walk-up` and
# `walk-side`, which is to the right, and `walks = { faces = "four" }` of `move/flat-top-down` chooses them. For all sides
# are `climb`, `cheer` (it holds up what it has found) and `take`. The origin is the ground between the feet.
''')


def beasts(folder, out):
    for name, theirs in MONSTERS.items():
        image = Image.open(f'{folder}/Actor/Monster/{theirs}/SpriteSheet.png').convert('RGBA')
        sheet, feet = Sheet(128), (8, 16)
        end = smoke(folder, sheet, 8)
        for side, x in SIDES:
            steps = [f'step-{side}-{i}' for i in range(4)]
            for i in range(4):
                sheet.add(steps[i], at(image, x, i), feet)
            sheet.add(f'white-{side}', flash(at(image, x, 0)), feet)
            sheet.clip(f'idle-{side}', steps, 4)
            sheet.clip(f'walk-{side}', steps, 8)
            sheet.clip(f'hurt-{side}', [f'white-{side}', steps[1], steps[1]], 12, 'once')
            sheet.clip(f'die-{side}', [f'white-{side}'] + end, 14, 'once')
        sheet.save(f'{out}/{name}', '''\
# A monster, one unit high. Its clips are there for three sides, such as `walk-down`, `walk-up` and `walk-side`, which is to
# the right, and `walks = { faces = "four", clips = ["idle", "walk", "hurt", "die"] }` of `move/flat-top-down` chooses them.
''')
    for name, (theirs, wide) in ANIMALS.items():
        sheet = Sheet(160)
        image = Image.open(f'{folder}/Actor/Animal/{theirs}.png').convert('RGBA')
        for i in range(2):
            frame = image.crop((i * wide, 0, min(image.width, (i + 1) * wide), image.height))
            sheet.add(f'step-{i}', frame, (wide // 2, image.height))
        sheet.clip('idle', ['step-0', 'step-1'], 1.5)
        sheet.clip('walk', ['step-0', 'step-1'], 6)
        sheet.clip('run', ['step-0', 'step-1'], 10)
        sheet.save(f'{out}/{name}', '# From the side. It looks to the right, and its origin is the ground.\n')


HOUSES = {'house': (0, 0, 4, 3), 'house-sand': (4, 0, 4, 3), 'house-stone': (8, 0, 4, 3), 'dojo': (12, 0, 4, 3), 'kitchen': (16, 0, 3, 3),
          'smithy': (19, 0, 4, 3), 'bakery': (23, 0, 3, 3), 'cottage': (26, 0, 3, 3), 'inn': (29, 0, 4, 4), 'longhouse': (25, 14, 4, 5),
          'hut': (0, 7, 3, 3), 'straw-hut': (3, 8, 3, 2), 'igloo': (0, 11, 3, 3)}
STREET = {'gate': (0, 5, 3, 2), 'stall': (16, 16, 3, 2), 'stall-2': (19, 16, 3, 2), 'statue-bear': (1, 15, 2, 3), 'statue-frog': (3, 17, 2, 2),
          'statue-monk': (3, 15, 2, 2), 'stone-bear': (1, 19, 2, 3), 'stone-frog': (3, 21, 2, 2), 'stone-monk': (3, 19, 2, 2),
          'pillar': (0, 15, 1, 3), 'oven': (29, 11, 2, 2), 'kiln': (31, 12, 2, 3), 'barrel': (18, 11, 1, 1), 'barrel-open': (18, 12, 1, 1),
          'barrel-fish': (16, 13, 1, 1), 'barrel-greens': (17, 13, 1, 1), 'barrel-apples': (18, 13, 1, 1), 'box-greens': (19, 14, 1, 1),
          'box-bread': (20, 14, 1, 1), 'box': (19, 15, 1, 1), 'box-eggs': (20, 15, 1, 1), 'sack': (21, 15, 1, 1), 'sack-heart': (21, 12, 1, 1),
          'sack-greens': (21, 14, 1, 1), 'swords': (14, 18, 1, 2), 'dummy': (14, 14, 1, 2), 'sign': (29, 16, 1, 1), 'sign-2': (30, 17, 1, 1),
          'pot-soup': (31, 10, 1, 1), 'pot': (32, 10, 1, 1), 'table': (29, 8, 2, 2), 'bench': (31, 15, 2, 1), 'log': (31, 16, 2, 1),
          'ladder': (24, 16, 1, 3), 'watchtower': (16, 6, 3, 5)}
BANNERS = ('cream', 'red', 'green', 'leaf', 'brown', 'violet', 'gold')
PLANTS = {'tree': (0, 0, 2, 2), 'pine': (2, 0, 2, 2), 'dead-tree': (4, 0, 2, 2), 'bonsai': (6, 0, 2, 2), 'pine-snow': (8, 0, 2, 2),
          'tree-snow': (12, 0, 2, 2), 'tree-pink': (14, 0, 2, 2), 'grove': (4, 2, 4, 3), 'grove-pine': (0, 2, 4, 3), 'grove-pink': (12, 2, 4, 3),
          'cherry': (0, 18, 3, 3), 'oak': (3, 18, 3, 3), 'oak-snow': (6, 18, 3, 3), 'oak-autumn': (9, 18, 3, 3), 'stump': (2, 8, 2, 2),
          'bamboo': (11, 8, 1, 3), 'rock': (13, 8, 2, 2), 'rock-grey': (16, 8, 2, 2), 'stone': (15, 9, 1, 1), 'stone-grey': (18, 9, 1, 1),
          'boulder': (17, 10, 4, 3), 'boulder-grey': (17, 14, 4, 3), 'crystal': (0, 14, 1, 1), 'crystal-blue': (1, 14, 1, 1),
          'crystal-pink': (2, 14, 1, 1), 'crystal-green': (3, 14, 1, 1), 'ore': (7, 14, 2, 2), 'ore-blue': (9, 14, 2, 2)}
GOODS = {'life-potion': 'Potion/LifePot', 'water-potion': 'Potion/WaterPot', 'milk': 'Potion/MilkPot', 'heart': 'Potion/Heart',
         'key': 'Treasure/GoldKey', 'key-silver': 'Treasure/SilverKey', 'cup': 'Treasure/GoldCup', 'riceball': 'Food/Onigiri', 'fish': 'Food/Fish',
         'meat': 'Food/Meat', 'sushi': 'Food/Sushi', 'noodles': 'Food/Noodle', 'honey': 'Food/Honey', 'scroll': 'Object/Scroll',
         'scroll-fire': 'Object/ScrollFire', 'scroll-ice': 'Object/ScrollIce', 'book': 'Object/Book', 'purse': 'Object/MoneyBag',
         'gem-green': 'Resource/GemGreen', 'gem-red': 'Resource/GemRed', 'gem-purple': 'Resource/GemPurple', 'gold': 'Resource/BarGold',
         'iron': 'Resource/BarIron', 'log-small': 'Resource/Branch', 'seed': 'Resource/Plant'}


def things(folder, out):
    house, nature = (Image.open(f'{folder}/Backgrounds/Tilesets/Tileset{n}.png').convert('RGBA') for n in ('House', 'Nature'))
    sheet = Sheet(512)
    for image, table in ((house, HOUSES), (house, STREET), (nature, PLANTS)):
        for name, (x, y, wide, high) in table.items():
            picture = at(image, x, y, wide, high)
            box = clear(picture).getchannel('A').getbbox()
            sheet.add(name, picture, ((box[0] + box[2]) // 2, box[3]))
    # Its roof is in the pack once, and its front with a door lies below that.
    farm = Image.new('RGBA', (64, 80))
    farm.paste(at(house, 25, 7, 4, 3), (0, 0))
    farm.paste(at(house, 25, 12, 4, 2), (0, 48))
    sheet.add('farm', farm, (32, 80))
    for i, name in enumerate(BANNERS):
        sheet.add(f'banner-{name}', at(house, 22 + i, 20, 1, 2), (8, 31))
    sheet.add('bridge', at(house, 9, 15, 4, 3), (32, 24))
    for name, file in GOODS.items():
        picture = Image.open(f'{folder}/Items/{file}.png').convert('RGBA')
        sheet.add(name, picture, (picture.width // 2, picture.height // 2))
    coin = Image.open(f'{folder}/Items/Treasure/Coin2.png').convert('RGBA')
    for i in range(4):
        sheet.add(f'coin-{i}', coin.crop((i * 10, 0, i * 10 + 10, 10)), (5, 5))
    sheet.clip('coin', [f'coin-{i}' for i in range(4)], 8)
    for name, file in (('chest', 'Little'), ('chest-red', 'Big')):
        picture = Image.open(f'{folder}/Items/Treasure/{file}TreasureChest.png').convert('RGBA')
        for i in range(2):
            sheet.add(f'{name}-{i}', at(picture, i, 0), (8, 14))
        sheet.clip(name, [f'{name}-0'], 1)
        sheet.clip(f'{name}-opens', [f'{name}-0', f'{name}-1'], 8, 'once')
    for colour in ('Red', 'Blue', 'Green', 'Yellow'):
        picture = Image.open(f'{folder}/Backgrounds/Animated/Flag/Flag{colour}16x16.png').convert('RGBA')
        for i in range(4):
            sheet.add(f'flag-{colour.lower()}-{i}', at(picture, i, 0), (4, 15))
        sheet.clip(f'flag-{colour.lower()}', [f'flag-{colour.lower()}-{i}' for i in range(4)], 7)
    sheet.clip('smoke', smoke(folder, sheet, 0), 14, 'once')
    shadow = Image.new('RGBA', (12, 5), EDGE + (0,))
    for y in range(5):
        for x in range(12):
            if ((x + .5) / 6 - 1) ** 2 + ((y + .5) / 2.5 - 1) ** 2 < 1.02:
                shadow.putpixel((x, y), (0x14, 0x1b, 0x1b, 255))
    sheet.add('shadow', shadow, (6, 2))
    sheet.save(out + '/things', '''\
# Houses, what stands in a street, plants, goods, and banners. A sprite shows one by its name, as in
# `sprite = { image = "sprites/town/things.webp", frame = "house" }`. The origin of all that stands is the ground.
''')


if __name__ == '__main__':
    folder, out = sys.argv[1:3]
    os.makedirs(out, exist_ok=True)
    tiles(folder, out)
    people(folder, out)
    ninjas(folder, out)
    beasts(folder, out)
    things(folder, out)
