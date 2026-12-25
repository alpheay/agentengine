"""Repacks the dungeon tiles of 0x72 for the engine: `python3 dungeon.py SOURCE OUT`, with the folder of `tile_list_v1.7`.

The walls get their 47 tiles in the order of the engine, cut into a lower and an upper half, so that somebody can stand
behind them. The floor gets a shadow along the walls. Water, lava, fires, clouds and the ends of all figures are made here.
"""
import math
import os
import random
import sys

from PIL import Image, ImageOps

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../pixel-platformer/art'))
from pixel import DOWN, DOWN_LEFT, DOWN_RIGHT, EDGE, LEFT, RIGHT, SUMS, UP, UP_LEFT, UP_RIGHT, Sheet, clear, save  # noqa: E402

T = 16
DARK, STONE, LIGHT, FLOOR, PALE = ((0x22,) * 3, (0x77, 0x5c, 0x55), (0xaa, 0x8d, 0x7a), (0x48, 0x3b, 0x3a), (0xd3, 0xbf, 0xa9))
WHITE, YELLOW, ORANGE, RED, BROWN = ((0xfd, 0xf7, 0xed), (0xfa, 0xcb, 0x3e), (0xee, 0x8e, 0x2e), (0xda, 0x4e, 0x38), (0x8f, 0x40, 0x29))
GREEN = (0x4b, 0xa7, 0x47)
CROSS = UP | RIGHT | DOWN | LEFT
# How the 47 tiles of a wall lie in its picture: which neighbours each of them has.
WALLS = [
    DOWN, RIGHT | DOWN, RIGHT | DOWN | LEFT, DOWN | LEFT,
    CROSS | UP_LEFT, RIGHT | DOWN | LEFT | DOWN_RIGHT, RIGHT | DOWN | LEFT | DOWN_LEFT, CROSS | UP_RIGHT,
    RIGHT | DOWN | DOWN_RIGHT, CROSS | DOWN_RIGHT | DOWN_LEFT, RIGHT | DOWN | LEFT | DOWN_RIGHT | DOWN_LEFT, DOWN | LEFT | DOWN_LEFT,
    UP | DOWN, UP | RIGHT | DOWN, CROSS, UP | DOWN | LEFT,
    UP | RIGHT | DOWN | DOWN_RIGHT, 255 - UP_LEFT, 255 - UP_RIGHT, UP | DOWN | LEFT | DOWN_LEFT,
    UP | RIGHT | DOWN | UP_RIGHT | DOWN_RIGHT, CROSS | UP_RIGHT | DOWN_LEFT, None, CROSS | UP_LEFT | DOWN_LEFT,
    UP, UP | RIGHT, UP | RIGHT | LEFT, UP | LEFT,
    UP | RIGHT | DOWN | UP_RIGHT, 255 - DOWN_LEFT, 255 - DOWN_RIGHT, UP | DOWN | LEFT | UP_LEFT,
    CROSS | UP_RIGHT | DOWN_RIGHT, 255, CROSS | UP_LEFT | DOWN_RIGHT, UP | DOWN | LEFT | UP_LEFT | DOWN_LEFT,
    0, RIGHT, RIGHT | LEFT, LEFT,
    CROSS | DOWN_LEFT, UP | RIGHT | LEFT | UP_RIGHT, UP | RIGHT | LEFT | UP_LEFT, CROSS | DOWN_RIGHT,
    UP | RIGHT | UP_RIGHT, UP | RIGHT | LEFT | UP_RIGHT | UP_LEFT, CROSS | UP_RIGHT | UP_LEFT, UP | LEFT | UP_LEFT]
HEROES = {'knight': 'knight_m', 'knight-red': 'knight_f', 'elf': 'elf_f', 'elf-boy': 'elf_m', 'wizard': 'wizzard_m', 'witch': 'wizzard_f',
          'lizard': 'lizard_m', 'lizard-red': 'lizard_f', 'dwarf': 'dwarf_m', 'dwarf-red': 'dwarf_f'}
MONSTERS = {'goblin': 'goblin', 'imp': 'imp', 'skeleton': 'skelet', 'tiny-zombie': 'tiny_zombie', 'angel': 'angel', 'orc': 'orc_warrior',
            'masked-orc': 'masked_orc', 'orc-shaman': 'orc_shaman', 'wogol': 'wogol', 'chort': 'chort', 'pumpkin': 'pumpkin_dude',
            'doctor': 'doc', 'ogre': 'ogre', 'big-zombie': 'big_zombie', 'big-demon': 'big_demon', 'zombie': 'zombie',
            'ice-zombie': 'ice_zombie', 'muddy': 'muddy', 'swampy': 'swampy', 'necromancer': 'necromancer', 'slug': 'slug',
            'tiny-slug': 'tiny_slug'}


class Source:
    def __init__(self, folder):
        self.folder = folder
        self.sheet = Image.open(f'{folder}/0x72_DungeonTilesetII_v1.7.png').convert('RGBA')
        self.floor = Image.open(f'{folder}/atlas_floor-16x16.png').convert('RGBA')
        self.places = {}
        for line in open(f'{folder}/tile_list_v1.7'):
            part = line.split()
            if len(part) == 5:
                # One frame has the wrong number in the list.
                self.places[part[0].replace('zombie_anim_f10', 'zombie_anim_f0') if part[0] == 'zombie_anim_f10' else part[0]] = [
                    int(n) for n in part[1:]]

    def __call__(self, name):
        x, y, w, h = self.places[name]
        return self.sheet.crop((x, y, x + w, y + h))

    def all(self, name):
        found = []
        while f'{name}_f{len(found)}' in self.places:
            found.append(self(f'{name}_f{len(found)}'))
        return found


def shade(tile, seed):
    """The shadow at the foot of a wall."""
    tile, chance = tile.copy(), random.Random(seed)
    for x in range(T):
        for y in range(3 + (chance.random() < .5) + 2 * (chance.random() < .18)):
            tile.putpixel((x, y), DARK + (255,))
    return tile


def pool(sides, i, count, colours, dashes):
    """Water or lava that lies lower than the floor: one sees the stone of its rear side."""
    deep, body, bright, foam = colours
    tile = Image.new('RGBA', (T, T), body + (255,))
    pixels = tile.load()
    turn = math.tau * i / count
    # Short lines that grow, wander and go out, dark ones and bright ones.
    for k, (left, y, wide) in enumerate(dashes):
        swell = math.sin(turn + k * 2.4)
        long = round(wide * (.62 + .38 * swell))
        for x in range(long):
            pixels[round(left - long / 2 + x + 1.4 * math.sin(turn + k)) % T, y] = (bright if k % 2 else deep) + (255,)
            if k % 2 == 0 and wide > 4 and 0 < x < long - 1:
                pixels[round(left - long / 2 + x + 1.4 * math.sin(turn + k)) % T, (y + 1) % T] = deep + (255,)
    if not sides & 1:
        for x in range(T):
            for y in range(6):
                pixels[x, y] = (DARK if y in (0, 5) or (x + (y > 2) * 4) % 8 == 0 else STONE if y in (1, 3) else FLOOR) + (255,)
            pixels[x, 6 + (math.sin(math.tau * x / T + turn) > .3)] = foam + (255,)
    for y in range(T):
        for bit, column in ((8, 0), (2, T - 1)):
            if not sides & bit:
                pixels[column, y] = DARK + (255,)
    if not sides & 4:
        for x in range(T):
            pixels[x, T - 1] = DARK + (255,)
    return tile


def tiles(source, out):
    high = Image.open(f'{source.folder}/atlas_walls_high-16x32.png').convert('RGBA')
    lower, upper = {}, {}
    for i, around in enumerate(WALLS):
        if around is not None:
            x, y = i % 12 * T, i // 12 * 32
            upper[around], lower[around] = high.crop((x, y, x + T, y + T)), high.crop((x, y + T, x + T, y + 32))
    all, lines = [], []

    def terrain(name, kind, pictures, tags=(), joins=(), vary=None):
        first = len(all)
        all.extend(pictures)
        more = (f', tags = {list(tags)}' if tags else '') + (f', joins = {list(joins)}' if joins else '')
        if vary:
            put = []
            for place, (often, others) in vary.items():
                put.append(f'{first + place} = {[first + place] * often + list(range(len(all), len(all) + len(others)))}')
                all.extend(others)
            more += f', vary = {{ {", ".join(put)} }}'
        numbers = f'"{first}-{first + len(pictures) - 1}"' if len(pictures) > 1 else f'[{first}]'
        lines.append(f'terrains.{name} = {{ kind = "{kind}", tiles = {numbers}{more} }}'.replace("'", '"'))
        return first
    straight = SUMS.index(LEFT | RIGHT)
    terrain('wall', 'blob', [lower[s] for s in SUMS], ['solid'], vary={straight: (9, [source('wall_hole_1'), source('wall_hole_2')])})
    terrain('wall-top', 'blob', [upper[s] for s in SUMS])
    floor = [source(f'floor_{n}') for n in range(1, 9)]
    on_floor = ['spikes', 'hole', 'ladder-down', 'stairs', 'basin-water', 'basin-lava', 'goo-base']
    shaded = shade(floor[0], 1)
    # With floor above it, it is plain, and without one it is at the foot of a wall.
    terrain('floor', 'sides', [floor[0] if s & 1 else shaded for s in range(16)], joins=on_floor, vary={
        15: (30, floor[1:]), 14: (3, [shade(f, 40 + i) for i, f in enumerate((floor[0], floor[0], floor[3]))])})
    terrain('floor-under', 'one', [floor[0]])
    for name, picture in (('hole', 'hole'), ('ladder-down', 'floor_ladder'), ('stairs', 'floor_stairs')):
        terrain(name, 'one', [source(picture)], ['hole'] if name == 'hole' else [])
    for name in ('red', 'blue', 'green', 'yellow'):
        terrain(f'banner-{name}', 'one', [source(f'wall_banner_{name}')])
    moving, clips = [], []

    def clip(name, frames, seconds):
        clips.append(f'clips.{name} = {{ frames = {frames}, {seconds} }}')
    spikes = source.all('floor_spikes_anim')
    first = terrain('spikes', 'one', spikes[:1], ['spikes'], ['floor'])
    all.extend(spikes[1:])
    clip('spikes', [first, first + 1, first + 2, first + 3, first + 2, first + 1], 'seconds = [1.2, 0.4, 0.05, 0.9, 0.06, 0.06]')
    moving.append(f'{first} = "spikes"')
    for name, colour in (('water', 'blue'), ('lava', 'red')):
        for part in ('mid', 'basin'):
            frames = source.all(f'wall_fountain_{part}_{colour}_anim')
            called = f'fountain-{name}' if part == 'mid' else f'basin-{name}'
            first = terrain(called, 'one', frames[:1])
            all.extend(frames[1:])
            clip(called, f'"{first}-{first + 2}"', 'fps = 8')
            moving.append(f'{first} = "{called}"')
    terrain('fountain-top', 'one', [source('wall_fountain_top_1')])
    terrain('goo', 'one', [source('wall_goo')])
    terrain('goo-base', 'one', [source('wall_goo_base')])
    for name, colours in (('water', ((0x41, 0x70, 0x89), (0x4b, 0x86, 0xb0), (0x56, 0x98, 0xcc), (0x72, 0xd6, 0xce))),
                          ('lava', ((0xb4, 0x3c, 0x34), RED, ORANGE, YELLOW)), ('slime', ((0x2f, 0x72, 0x52), (0x3b, 0x8f, 0x4c), GREEN, (0x97, 0xda, 0x3f)))):
        count = 6
        dashes = ((4, 10, 6), (11, 8, 4), (12, 13, 5), (3, 14, 4))
        others = ((10, 3, 7), (5, 7, 3), (4, 12, 4), (13, 10, 5)), ((7, 8, 5), (12, 12, 3))
        pictures = [[pool(sides, i, count, colours, dashes) for i in range(count)] for sides in range(16)]
        # The middle and the long sides have more, so that a lake has no pattern.
        more = [(sides, [pool(sides, i, count, colours, other) for i in range(count)]) for sides in (15, 14, 11) for other in others]
        pictures += [frames for _, frames in more]
        first = terrain(name, 'sides', [f[0] for f in pictures[:16]], [name], vary={
            sides: (1, [frames[0] for s, frames in more if s == sides]) for sides in (15, 14, 11)})
        for s, frames in enumerate(pictures):
            later = len(all)
            all.extend(frames[1:])
            clip(f'{name}-{s}', [first + s] + list(range(later, later + count - 1)), 'fps = 6')
            moving.append(f'{first + s} = "{name}-{s}"')
    across = 24
    whole = Image.new('RGBA', (across * T, (len(all) + across - 1) // across * T), EDGE + (0,))
    for i, tile in enumerate(all):
        whole.paste(clear(tile), (i % across * T, i // across * T))
    save(whole, out + '/tiles')
    with open(out + '/tiles.toml', 'w') as text:
        text.write('''\
# Tiles of 16 pixels, seen from above at a slant. `wall` is two cells high: `wall-top` has the upper halves, for a second
# layer one cell higher. Below a wall belongs `floor-under`. The floor has a shadow below a wall, and `water`, `lava` and `slime` find their sides and move.
# On a wall: `banner-red`, -blue, -green, -yellow, `goo` above `goo-base`, `fountain-water` or -lava with `basin-water` below it.
pixels_per_unit = 16
grid = { size = [16, 16] }
''' + '\n'.join(lines) + '\n\n' + '\n'.join(clips) + '\n\n[moving]\n' + '\n'.join(moving) + '\n')


def white(picture):
    """All of it lights up for a moment, when it is hit."""
    out = Image.new('RGBA', picture.size, WHITE + (0,))
    out.paste(Image.new('RGBA', picture.size, WHITE + (255,)), (0, 0), clear(picture).getchannel('A'))
    return out


def cloud(i, size=26):
    """How somebody is gone: a cloud that breaks into rings."""
    picture = Image.new('RGBA', (size, size), EDGE + (0,))
    pixels, chance = picture.load(), random.Random(7)
    balls = [(math.tau * (k + chance.random() * .5) / 7, chance.uniform(.7, 1.15)) for k in range(7)]
    t = (i + 1) / 6
    for y in range(size):
        for x in range(size):
            for angle, wide in balls:
                far = 1.5 + 8.5 * t ** .6
                radius = (5.4 * wide) * (1 - t ** 2.2)
                hole = radius * max(0, t * 1.7 - .55)
                away = math.hypot(x + .5 - size / 2 - math.cos(angle) * far, y + .5 - size / 2 + math.sin(angle) * far * .8 + 3 * t)
                if hole <= away < radius:
                    low = y + .5 - size / 2 + math.sin(angle) * far * .8 + 3 * t > radius * .25
                    pixels[x, y] = (PALE if low else WHITE) + (255,)
                    break
    return picture


def figures(source, out):
    clouds = [cloud(i) for i in range(5)]
    for name, theirs in {**HEROES, **MONSTERS}.items():
        sheet = Sheet(160)
        stand, run = source.all(f'{theirs}_idle_anim'), source.all(f'{theirs}_run_anim')
        if not stand:
            stand = source.all(f'{theirs}_anim')
        hit = source.all(f'{theirs}_hit_anim')
        wide, high = stand[0].size
        feet = (wide // 2, high)
        for part, frames in (('stand', stand), ('run', run), ('hit', hit)):
            for i, frame in enumerate(frames):
                sheet.add(f'{part}-{i}', frame, feet)
        # All that moves without legs of its own glides, with the same frames.
        go = 'run' if run else 'stand'
        steps = ', events = { 0 = "footstep", 2 = "footstep" }' if run else ''
        sheet.clip('idle', [f'stand-{i}' for i in range(4)], 5)
        sheet.clip('walk', [f'{go}-{i}' for i in range(4)], 7, more=steps)
        sheet.clip('run', [f'{go}-{i}' for i in range(4)], 11, more=steps)
        pained = hit[0] if hit else run[1] if run else stand[1]
        sheet.add('white', white(pained), feet)
        sheet.add('pain', pained, (feet[0] + 1, feet[1]))
        sheet.clip('hurt', ['white', 'white', 'pain', 'pain', 'stand-0'], 16, 'once')
        # A blow is a lunge: back a little, far forward, and home. The weapon is a sprite of its own.
        blow = (run or stand)[1]
        for i, (picture, x, y) in enumerate(((stand[2], -2, 0), (blow, 3, 1), (blow, 5, 0), (stand[0], 2, 0))):
            sheet.add(f'blow-{i}', picture, (feet[0] - x, feet[1] + y))
        sheet.clip('strike', ['blow-0', 'blow-0', 'blow-1', 'blow-2', 'blow-2', 'blow-3'], 18, 'once',
                   ', events = { 2 = "swing", 3 = "hit", 5 = "cancel" }')
        if name in HEROES:
            # On its back, with its feet where they were.
            body = clear(pained)
            body = body.crop(body.getchannel('A').getbbox()).rotate(90, expand=True)
            sheet.add('lying', body, (body.width - feet[0] + 3, body.height - 2))
            sheet.add('falls', pained, (feet[0] + 3, feet[1] + 3))
            sheet.clip('die', ['white', 'pain', 'falls', 'falls', 'lying'], 12, 'once')
        else:
            for i, picture in enumerate(clouds):
                sheet.add(f'cloud-{i}', picture, (13, 13 + high * 2 // 5))
            sheet.pictures['none'] = Image.new('RGBA', (1, 1), EDGE + (0,))
            sheet.clip('die', ['white', 'pain'] + [f'cloud-{i}' for i in range(5)] + ['none'], 14, 'once')
        sheet.save(f'{out}/{name}', '''\
# %s high. It looks to the right, and its origin is the ground between its feet.
''' % f'{high / 16:g} units')


def fire(i, count, wide, high):
    """A flame of whole pixels that goes round."""
    picture = Image.new('RGBA', (wide + 4, high + 3), EDGE + (0,))
    pixels, turn = picture.load(), math.tau * i / count
    for y in range(high):
        up = y / high
        lean = 1.3 * up * math.sin(turn + up * 5)
        half = wide / 2 * (1 - up) ** .55 * (.72 + .28 * math.sin(up * 9 - turn * 1 + 1)) * min(1, .62 + up * 3)
        for x in range(wide + 4):
            away = abs(x + .5 - (wide + 4) / 2 - lean)
            if away < half + .2:
                colour = WHITE if away < half * .3 and up < .3 else YELLOW if away < half * .62 and up < .62 else ORANGE if away < half * .95 and up < .85 else RED
                pixels[x, high + 2 - y] = colour + (255,)
    # One spark that flies away.
    k = i / count
    x, y = round((wide + 4) / 2 + 2 * math.sin(turn)), round((1 - k) * 3)
    if picture.getpixel((x, y))[3] == 0:
        pixels[x, y] = ORANGE + (255,)
    return picture


def things(source, out):
    sheet = Sheet(256)
    door = Image.new('RGBA', (64, 48), EDGE + (0,))
    door.paste(source('doors_frame_top'), (16, 0))
    door.paste(source('doors_frame_left'), (0, 16))
    door.paste(source('doors_frame_right'), (48, 16))
    leaf, opened = source('doors_leaf_closed'), source('doors_leaf_open')
    half = Image.new('RGBA', (32, 32), EDGE + (0,))
    narrow = leaf.resize((17, 32), Image.NEAREST)
    half.paste(narrow, (0, 0), narrow)
    half.alpha_composite(opened)
    for i, inside in enumerate((leaf, half, opened)):
        picture = door.copy()
        if i:
            # It is dark behind it, whatever is there.
            dark = Image.new('RGBA', (32, 32), EDGE + (0,))
            dark.paste(DARK + (255,), (0, 0, 32, 14))
            for x in range(32):
                dark.paste(DARK + (255,), (x, 14, x + 1, 16 + (x * 7 % 5 > 2)))
            picture.alpha_composite(clear(dark), (16, 16))
        picture.alpha_composite(inside, (16, 16))
        sheet.add(f'door-{i}', picture, (32, 48))
    sheet.clip('door-closed', ['door-0'], 1)
    sheet.clip('door-opens', ['door-0', 'door-1', 'door-2'], 10, 'once')
    sheet.clip('door-open', ['door-2'], 1)
    sheet.clip('door-closes', ['door-2', 'door-1', 'door-0'], 10, 'once')
    for kind in ('full', 'empty', 'mimic'):
        frames = source.all(f'chest_{kind}_open_anim')
        for i, frame in enumerate(frames):
            sheet.add(f'chest-{kind}-{i}' if i else 'chest-0', frame, (8, 15))
        names = ['chest-0', f'chest-{kind}-1', f'chest-{kind}-2']
        if kind == 'mimic':
            sheet.clip('mimic-bites', [names[0], names[1], names[2], names[2], names[1]] * 2, 12, 'loop', ', events = { 2 = "hit", 7 = "hit" }')
        else:
            sheet.clip(f'chest-{kind}', names, 9, 'once')
    sheet.clip('chest', ['chest-0'], 1)
    coin = source.all('coin_anim')
    for i, frame in enumerate(coin):
        sheet.add(f'coin-{i}', frame, (3, 4))
    sheet.clip('coin', [f'coin-{i}' for i in range(len(coin))], 9)
    for i, frame in enumerate(source.all('bomb')):
        sheet.add(f'bomb-{i}', frame, (8, 15))
    sheet.clip('bomb', ['bomb-1', 'bomb-2'], 8)
    for size in ('', '-big'):
        for colour in ('red', 'blue', 'green', 'yellow'):
            sheet.add(f'flask{size}-{colour}', source('flask_' + ('big_' if size else '') + colour), (8, 14))
    for i, name in enumerate(('empty', 'half', 'full')):
        sheet.add(f'heart-{name}', source(f'ui_heart_{name}'), (6, 6))
    sheet.add('crate', source('crate'), (8, 22))
    sheet.add('skull', source('skull'), (8, 12))
    sheet.add('column', source('column'), (8, 38))
    for colour in ('red', 'blue'):
        sheet.add(f'button-{colour}', source(f'button_{colour}_up'), (8, 8))
        sheet.add(f'button-{colour}-down', source(f'button_{colour}_down'), (8, 8))
    sheet.add('lever-left', source('lever_left'), (8, 13))
    sheet.add('lever-right', source('lever_right'), (8, 13))
    # Weapons stand upright, and are held at a quarter of their height.
    for name in source.places:
        if name.startswith('weapon_'):
            picture = source(name)
            called = name[7:].replace('regular_', '').replace('_', '-').replace('baton-with-spikes', 'club')
            hold = 13 if called.startswith('bow') else picture.height - 5 if 'sword' in name or picture.height < 24 else picture.height * 2 // 3
            sheet.add(called, picture, (picture.width // 2, hold))
    count = 6
    for i in range(count):
        picture = Image.new('RGBA', (12, 20), EDGE + (0,))
        flame = fire(i, count, 6, 10)
        picture.alpha_composite(flame, (1, 0))
        for y, row in enumerate(('.oooo.', 'ossSSo', '.oSSo.', '..So..', '..So..', '..oo..')):
            for x, letter in enumerate(row):
                if letter != '.':
                    picture.putpixel((x + 3, 12 + y), ({'o': DARK, 's': LIGHT, 'S': STONE}[letter]) + (255,))
        sheet.add(f'torch-{i}', picture, (6, 13))
        picture = Image.new('RGBA', (18, 28), EDGE + (0,))
        picture.alpha_composite(fire(i, count, 11, 15), (1, 0))
        for y, row in enumerate(('.oooooooooo.', 'osSsSsSsSsSo', 'oSSSSSSSSSSo', '.oSFFFFFFSo.', '..oFFFFFFo..', '...oSFFSo...', '..oSo..oSo..', '.oSo....oSo.', '.oo......oo.')):
            for x, letter in enumerate(row):
                if letter != '.':
                    picture.putpixel((x + 3, 16 + y), ({'o': DARK, 's': LIGHT, 'S': STONE, 'F': FLOOR}[letter]) + (255,))
        sheet.add(f'brazier-{i}', picture, (9, 23))
    sheet.clip('torch', [f'torch-{i}' for i in range(count)], 10)
    sheet.clip('brazier', [f'brazier-{i}' for i in range(count)], 10)
    for i in range(5):
        sheet.add(f'cloud-{i}', cloud(i), (13, 13))
    sheet.pictures['none'] = Image.new('RGBA', (1, 1), EDGE + (0,))
    sheet.clip('cloud', [f'cloud-{i}' for i in range(5)] + ['none'], 14, 'once')
    # The trail of a blade that goes round from above to below, before whoever holds it.
    for i, (start, end, thick) in enumerate(((100, 40, 3), (95, -30, 5), (40, -70, 4), (-30, -80, 2))):
        picture = Image.new('RGBA', (30, 44), EDGE + (0,))
        for y in range(44):
            for x in range(30):
                far, angle = math.hypot(x + .5, y + .5 - 22), math.degrees(math.atan2(22 - y - .5, x + .5))
                if end < angle < start:
                    along = (angle - end) / (start - end)
                    if 20 - thick * math.sin(math.pi * min(1, 1.15 * (1 - along) + .08)) < far < 20:
                        picture.putpixel((x, y), (WHITE if far > 18 or i < 2 else PALE) + (255,))
        sheet.add(f'slash-{i}', picture, (0, 22))
    sheet.clip('slash', [f'slash-{i}' for i in range(4)] + ['none'], 24, 'once')
    # Under everybody. The sprite makes it half clear.
    for name, wide, high in (('shadow', 12, 5), ('shadow-big', 24, 8)):
        picture = Image.new('RGBA', (wide, high), EDGE + (0,))
        for y in range(high):
            for x in range(wide):
                if ((x + .5) / wide * 2 - 1) ** 2 + ((y + .5) / high * 2 - 1) ** 2 < 1.02:
                    picture.putpixel((x, y), (0x14, 0x0c, 0x11, 255))
        sheet.add(name, picture, (wide // 2, high // 2))
    sheet.save(out + '/things', '''\
# Doors, chests, fires, flasks, weapons and what else is in a dungeon. A sprite shows one by its name, as in
# `sprite = { image = "sprites/dungeon/things.webp", frame = "flask-red" }`. The origin is the ground, or the handle of a
# weapon, which stands upright. A door is four cells wide with its frame, and its opening has two.
''')


if __name__ == '__main__':
    source, out = Source(sys.argv[1]), sys.argv[2]
    os.makedirs(out, exist_ok=True)
    tiles(source, out)
    figures(source, out)
    things(source, out)
