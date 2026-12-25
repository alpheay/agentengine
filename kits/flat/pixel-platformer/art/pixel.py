"""Repacks Sunny Land for the engine: `python3 pixel.py ASSETS OUT`, with its folder `Assets`.

The ground gets all 47 tiles out of the nine of the pack, by quarters, and water is drawn in the colours of its sea.
What lies below the grass, the flash of a gem and the light edge of the enemies are drawn here too.
Everything else is packed without empty cells, with names, clips and pivots, and all figures look to the right.
"""
import math
import os
import sys

from PIL import Image, ImageOps

T = 16
EDGE = (0x32, 0x2c, 0x43)
UP, UP_RIGHT, RIGHT, DOWN_RIGHT, DOWN, DOWN_LEFT, LEFT, UP_LEFT = (1 << k for k in range(8))
SUMS = [s for s in range(256) if all(
    s & one and s & other or not s & here
    for here, one, other in ((UP_RIGHT, UP, RIGHT), (DOWN_RIGHT, DOWN, RIGHT), (DOWN_LEFT, DOWN, LEFT), (UP_LEFT, UP, LEFT)))]


def save(image, file):
    image.save(file + '.webp', lossless=True, quality=100, method=6, exact=True)
    print(os.path.basename(file), image.size, os.path.getsize(file + '.webp'))


def clear(image):
    """One colour where nothing can be seen, so that the file is small."""
    image = image.convert('RGBA')
    seen = image.getchannel('A').point(lambda v: 255 if v > 127 else 0)
    out = Image.new('RGBA', image.size, EDGE + (0,))
    out.paste(image, (0, 0), seen)
    out.putalpha(seen)
    return out


def without(image, colour):
    """This colour becomes a hole."""
    image = image.copy()
    pixels = image.load()
    for y in range(image.height):
        for x in range(image.width):
            if pixels[x, y][:3] == colour:
                pixels[x, y] = EDGE + (0,)
    return image


def blob(nine):
    """47 tiles out of nine: each quarter of a tile only asks the three neighbours that it touches."""
    top_left, top, top_right, left, middle, right, low_left, low, low_right = nine
    out = []
    for s in SUMS:
        tile = Image.new('RGBA', (T, T))
        for (x, y), above, beside, corner, (both, only_above, only_beside, none) in (
                ((0, 0), UP, LEFT, UP_LEFT, (middle, left, top, top_left)),
                ((8, 0), UP, RIGHT, UP_RIGHT, (middle, right, top, top_right)),
                ((0, 8), DOWN, LEFT, DOWN_LEFT, (middle, left, low, low_left)),
                ((8, 8), DOWN, RIGHT, DOWN_RIGHT, (middle, right, low, low_right))):
            box = (x, y, x + 8, y + 8)
            here = both if s & above and s & beside else only_above if s & above else only_beside if s & beside else none
            quarter = here.crop(box)
            if s & above and s & beside and not s & corner:
                # Some of the stones of the side, around the corner where a neighbour is missing.
                stones = (left if x == 0 else right).crop(box).load()
                pixels = quarter.load()
                for v in range(8):
                    for u in range(8):
                        away = (u if x == 0 else 7 - u) + (v if y == 0 else 7 - v)
                        if away < 7:
                            pixels[u, v] = stones[u, v]
            tile.paste(quarter, (x, y))
        out.append(tile)
    return out


# What lies in the ground. `.` is the ground itself, `d` and `l` are a little darker and lighter than that.
ROOTS = ('''
...rR...........
...rR.......r...
....rR......r...
....rR.....rR...
...rRr.....r....
..rR..r...rr....
..r...rr..r.r...
.rR....r.r......
.r......r.......
.r.....rr.......
r......r........
.......r........
........r.......
................
................
................
''', '''
........rR......
........rR......
.........rR.....
.........rR.....
.........rrR....
........rR.r....
.......rR...r...
......rR....rr..
......r.......r.
.....rr.......r.
.....r..........
....r...........
................
................
................
................
''', '''
.r...........r..
.rR..........r..
..r.........r...
..rr........r...
..r.r......rr...
.r...r.....r....
.r.........r....
r...............
................
................
................
......l..l......
.......d........
................
................
................
''')
BITS = ('''
................
................
................
....sss.........
...sSSss........
...sSsss........
...sssd.........
....dd..........
................
.............ss.
............sSs.
............ssd.
.......l........
................
................
................
''', '''
................
................
...........l....
...dd...........
................
................
.......d........
................
..........sss...
.........sSSss..
.........sSsssd.
...ss.....sssd..
..sSs......dd...
...sd...........
................
................
''', '''
................
.l..............
................
......dd........
.....d..d.......
.........dd.....
................
................
................
..l.........l...
................
....d...........
...d.dd.........
.......d........
................
................
''')
BONES = ('''
................
................
................
................
...bB...........
..BbbB.....bB...
...bbbB...bbbB..
.....bbBBBbbb...
......bbbbb.....
......BbbB......
.......bB.......
.......dd.......
................
................
................
................
''', '''
................
................
................
................
.....BBBBB......
....BbbbbbB.....
....bbbbbbb.....
....bkkbkkb.....
....bkkbkkb.....
....bbbkbbb.....
.....bbbbb......
.....b.b.b......
......ddd.......
................
................
................
''', '''
................
................
................
.....BBBB.......
....BddddB......
...Bd.BB.dB.....
...Bd.BdBdB.....
...Bd..dBdB.....
...bBdddBdb.....
....bBBBddb.....
.....dddbb......
....bbbbb.......
................
................
................
................
''')
LIGHTS = ('''
................
................
................
................
................
.......C........
......cCe...C...
......cCe..cCe..
...C..cCe..cCe..
..cCe.cCe.cCee..
..cCee.cCecCe...
...cCe.cCCCe....
....dcCCcCed....
.....dddddd.....
................
................
''', '''
................
................
................
................
................
................
......p.........
.....qPp........
.....qPpp..p....
....qqPpp.qPp...
.....qPp..qPp...
....d.qPpqPpd...
.....ddddddd....
................
................
................
''', '''
................
................
...C............
..cCe...........
...e............
................
................
................
...........p....
..........qPp...
...........q....
................
......C.........
.....cCe........
......e.........
................
''')
# Three layers of ground, each darker than the one above it: the ground, a little darker, a little lighter, and stones.
LAYERS = (('#693f55', '#4f2e44', '#85536a', '#9c5a58', '#c98765'),
          ('#5e384f', '#472a40', '#754963', '#8c5561', '#b57c6d'),
          ('#533149', '#3c2339', '#684059', '#7c4c5f', '#a06e70'))


def coloured(text):
    return tuple(int(text[i:i + 2], 16) for i in (1, 3, 5)) + (255,)


def under(rows, layer, above=None):
    """A tile of the ground with something in it. With `above` the layer above it still hangs into it."""
    ground, dark, light, stone, bright = LAYERS[layer]
    of = {'.': ground, 'd': dark, 'l': light, 's': stone, 'S': bright, 'r': stone, 'R': bright, 'k': dark,
          'b': '#a68b97', 'B': '#cfbab6', 'c': '#4f8fb0', 'C': '#c4f1f0', 'e': '#6fc3d2', 'q': '#8a4590', 'P': '#ffd0f0', 'p': '#d873b8'}
    tile = Image.new('RGBA', (T, T), coloured(ground))
    for y, row in enumerate(rows.strip('\n').split('\n')):
        for x, letter in enumerate(row):
            tile.putpixel((x, y), coloured(of[letter]))
    if above is not None:
        # An edge of steps, which fits to itself at both sides.
        edge = [7, 7, 8, 8, 8, 6, 6, 5, 5, 5, 6, 6, 9, 9, 9, 7]
        for x in range(T):
            for y in range(edge[x]):
                tile.putpixel((x, y), coloured(LAYERS[above][0]))
            for y, colour in ((edge[x], dark), (edge[x] + 1, dark if x % 4 == 1 else ground)):
                tile.putpixel((x, y), coloured(colour))
    return tile


def deeper(picture, behind, layer):
    """The same stones in a deeper layer, before this tile of it."""
    out = behind.copy()
    change = {(0x96, 0x4b, 0x4c, 255): coloured(LAYERS[layer][3]), (0xb3, 0x69, 0x50, 255): coloured(LAYERS[layer][4])}
    pixels = zip(picture.convert('RGBA').getdata(), behind.getdata())
    out.putdata([change.get(pixel, below) for pixel, below in pixels])
    return out


def walled(layer, seam):
    """Worked stone from inside: large blocks, whose seams are not in one line."""
    tile = Image.new('RGBA', (T, T), coloured(LAYERS[layer][0]))
    dark, light = coloured(LAYERS[layer][1]), coloured(LAYERS[layer][2])
    for x in range(T):
        tile.putpixel((x, 15), dark)
        if x % 7 not in (3, 4):
            tile.putpixel((x, 0), light)
    for y in range(15) if seam is not None else ():
        tile.putpixel((seam, y), dark)
        if y % 6 < 4:
            tile.putpixel((seam + 1, y), light)
    return tile


def spark(number, count=6):
    """The flash of something that is taken: a thin ring that breaks up, hardly larger than a gem, and four small sparks. The
    middle stays free, because somebody stands there."""
    out = Image.new('RGBA', (22, 22), EDGE + (0,))
    done = number / (count - 1)
    white, pale, gold = (255, 255, 255, 255), (0xff, 0xf6, 0xc9, 255), (0xff, 0xdf, 0x7a, 255)
    far = 5.2 + 3.4 * (1 - (1 - done) ** 2)
    for y in range(22):
        for x in range(22):
            dx, dy = x - 10.5, y - 10.5
            turn = math.atan2(dy, dx) / math.tau * 16 % 2
            if abs(math.hypot(dx, dy) - far) < 0.55 and number < count - 1 and (turn < 2 - 1.8 * done):
                out.putpixel((x, y), white if number < 2 else pale)
    reach = 5 + 4.5 * done
    for k in range(4):
        x, y = (round(10.5 + reach * f(math.tau * (k + 0.5) / 4)) for f in (math.cos, math.sin))
        arms = [(0, 0, white)] + ([(1, 0, gold), (-1, 0, gold), (0, 1, gold), (0, -1, gold)] if number in (1, 2, 3) else [])
        for dx, dy, colour in arms:
            if 0 <= x + dx < 22 and 0 <= y + dy < 22:
                out.putpixel((x + dx, y + dy), colour)
    return out


def edged(frame, light):
    """An enemy with a light line around it, as if the moon stood behind it: it is seen in front of everything. Below its feet
    there is none."""
    out = Image.new('RGBA', (frame.width + 2, frame.height + 2), EDGE + (0,))
    body = clear(frame)
    out.paste(body, (1, 1))
    seen = lambda x, y: 0 <= x < body.width and 0 <= y < body.height and body.getpixel((x, y))[3] > 0
    for y in range(out.height):
        for x in range(out.width):
            if not seen(x - 1, y - 1) and any(seen(x - 1 + u, y - 1 + v) for u, v in ((0, 1), (1, 0), (-1, 0))):
                out.putpixel((x, y), coloured(light))
    return out


def water(deep, count=8):
    """A tile of sea. Its surface goes by one tile in a round, and the light below it the other way."""
    blue, light, pale, foam = (0x2f, 0xbd, 0xff), (0x2e, 0xd6, 0xfc), (0x88, 0xfc, 0xe3), (0xd6, 0xf3, 0xff)
    out = []
    for i in range(count):
        tile = Image.new('RGBA', (T, T), blue + (205,))
        pixels = tile.load()
        for x in range(T):
            if not deep:
                y = 3 + round(1.4 * math.sin(math.tau * (x / T - i / count)))
                for v in range(y):
                    pixels[x, v] = EDGE + (0,)
                pixels[x, y] = foam + (255,)
                pixels[x, y + 1] = pale + (230,)
                pixels[x, y + 2] = light + (215,)
                if (x + 2 * i) % T < 5:
                    pixels[x, y + 5] = light + (215,)
            for v, from_x, wide in ((11, 2, 6), (13, 10, 4)) if not deep else ((3, 0, 5), (8, 9, 6), (14, 4, 3)):
                if (x - from_x - 2 * i) % T < wide:
                    pixels[x, v] = light + (215,)
        out.append(tile)
    return out


class Sheet:
    """Pictures of any size in one, with names."""

    def __init__(self, wide):
        self.wide, self.pictures, self.pivots, self.clips = wide, {}, {}, []

    def add(self, name, picture, pivot=None):
        """`pivot` is in pixels from the upper left. What is empty around the picture is cut away."""
        picture = clear(picture)
        box = picture.getchannel('A').getbbox() or (0, 0, 1, 1)
        self.pictures[name] = picture.crop(box)
        if pivot:
            self.pivots[name] = (pivot[0] - box[0], pivot[1] - box[1])

    def clip(self, name, frames, fps, mode='loop', more=''):
        self.clips.append(f'clips.{name} = {{ frames = [{", ".join(chr(34) + f + chr(34) for f in frames)}], fps = {fps}, mode = "{mode}"{more} }}')

    def save(self, file, about):
        x = y = high = used = 0
        spot, seen = {}, {}
        for name in sorted(self.pictures, key=lambda n: (-self.pictures[n].height, n)):
            w, h = self.pictures[name].size
            # What looks the same is there once, also with another pivot.
            same = (w, h, self.pictures[name].tobytes())
            if same not in seen:
                if x + w > self.wide:
                    x, y, high = 0, y + high, 0
                seen[same] = (x, y, w, h)
                x, high = x + w, max(high, h)
                used = max(used, x)
            spot[name] = seen[same]
        whole = Image.new('RGBA', (used, y + high), EDGE + (0,))
        for name, place in spot.items():
            whole.paste(self.pictures[name], place[:2])
        save(whole, file)
        with open(file + '.toml', 'w') as text:
            text.write(about + 'pixels_per_unit = 16\n\n' + '\n'.join(self.clips))
            text.write('\n\n[frames]\n' + '\n'.join(f'{n} = {list(spot[n])}' for n in sorted(spot)))
            text.write('\n\n[pivots]\n' + '\n'.join(
                f'{n} = [{px / spot[n][2]:.6f}, {1 - py / spot[n][3]:.6f}]' for n, (px, py) in sorted(self.pivots.items())) + '\n')


def tiles(source, out):
    sheet = clear(Image.open(f'{source}/environment/tileset.png'))
    props = lambda name: clear(Image.open(f'{source}/environment/Props/{name}.png'))
    at = lambda x, y: sheet.crop((x * T, y * T, x * T + T, y * T + T))
    dark = (0x32, 0x2c, 0x43)
    sides = [at(1, 3), at(3, 3), at(5, 3), at(1, 5), at(3, 5), at(5, 5)]
    all, lines, slopes = [], [], []
    # What lies deeper comes after everything else, so that no tile gets another number.
    LATER, later = 208, []
    many = lambda all, times=1: [(picture, times) for picture in all]
    plain = [under('\n'.join(['.' * T] * T), layer) for layer in range(3)]
    into = [under('\n'.join(['.' * T] * T), layer, above=layer - 1) for layer in (1, 2)]
    # Each of them to both sides, so that two beside each other are seldom the same.
    put_in = lambda pictures, layer: [turn(under(rows, layer)) for rows in pictures for turn in (Image.Image.copy, ImageOps.mirror)]
    soil = {
        1: many(put_in(ROOTS, 0)) + many(put_in(BITS, 0)) + [(plain[0], 5)],
        2: [(into[0], 1), (ImageOps.mirror(into[0]), 1)],
        3: many(put_in(BITS, 1), 3) + many(put_in(BONES, 1)) + many(put_in(LIGHTS[2:], 1)) + [(plain[1], 26)],
        5: [(into[1], 1), (ImageOps.mirror(into[1]), 1)],
        6: many(put_in(BITS, 2), 3) + many(put_in(BONES, 2)) + many(put_in(LIGHTS, 2)) + [(plain[2], 30)]}
    stone = {row: [(walled(layer, seam), 1) for seam in (None, 4, 10)] for row, layer in ((1, 0), (3, 1), (6, 2))}
    around = ['ground', 'earth', 'stones', 'pebbles']

    def terrain(name, kind, pictures, tags=(), joins=(), deep=None):
        first = len(all)
        all.extend(pictures)
        tiles = f'"{first}-{len(all) - 1}"' if len(pictures) > 1 else f'[{first}]'
        more = (f', tags = {list(tags)}' if tags else '') + (f', joins = {list(joins)}' if joins else '')
        deeper = []
        for rows, others in (deep or {}).items():
            numbers = []
            for picture, times in others:
                if picture not in later:
                    later.append(picture)
                numbers += [LATER + later.index(picture)] * times
            deeper.append(f'{rows} = {numbers}')
        more += f', deep = {{ {", ".join(deeper)} }}' if deeper else ''
        lines.append(f'terrains.{name} = {{ kind = "{kind}", tiles = {tiles}{more} }}'.replace("'", '"'))
        return first
    names = ['down', 'down-foot', 'down-long-a', 'down-long-b', 'down-long-foot', 'down-long-foot-b',
             'up', 'up-foot', 'up-long-a', 'up-long-b', 'up-long-foot', 'up-long-foot-b']
    for land, top, x, steep in (('ground', [at(1, 1), at(3, 1), at(5, 1)], 19, 20), ('earth', [at(7, 1)] * 3, 13, 14)):
        before = '' if land == 'ground' else 'earth-'
        joins = [before + n for n in names] + ['ground' if before else 'earth', 'stones', 'pebbles']
        terrain(land, 'blob', blob(top + sides), ['solid'], joins, soil)
        around += joins[:len(names)]
        hole = (lambda p: without(p, dark)) if before else (lambda p: p)
        for name, picture, heights in (
                ('up', at(steep, 4), (0, 1)), ('up-foot', at(steep, 5), None),
                ('up-long-a', at(x, 1), (0, .5)), ('up-long-b', at(x + 1, 1), (.5, 1)),
                ('up-long-foot', at(x, 2), None), ('up-long-foot-b', at(x + 1, 2), None),
                ('down', at(steep + 2, 4), (1, 0)), ('down-foot', at(steep + 2, 5), None),
                ('down-long-a', at(x + 3, 1), (1, .5)), ('down-long-b', at(x + 4, 1), (.5, 0)),
                ('down-long-foot-b', at(x + 3, 2), None), ('down-long-foot', at(x + 4, 2), None)):
            number = terrain(before + name, 'one', [hole(picture) if heights else picture], [] if heights else ['solid'])
            if heights:
                slopes.append(f'{number} = {list(heights)}')
    frame = [at(x, y) for y in (7, 9, 11) for x in (15, 17, 19)]
    terrain('temple', 'blob', blob(frame), ['solid'], (), stone)

    def row(left, middle, right):
        alone = left.copy()
        alone.paste(right.crop((8, 0, 16, 16)), (8, 0))
        return [alone, left, middle, right]
    terrain('ledge', 'row', row(at(15, 14), at(17, 14), at(19, 14)), ['solid'])
    terrain('log', 'row', row(at(9, 1), at(10, 1), ImageOps.mirror(at(9, 1))), ['solid'])
    for name, picture, tags in (
            ('plank', props('small-platform'), ['solid']), ('crate', props('crate'), ['solid']), ('block', props('block'), ['solid']),
            ('maze', at(1, 20), ['solid']), ('post', at(10, 10), []), ('ladder', without(at(7, 10), dark), ['ladder']),
            ('stones', at(5, 7), ['solid']), ('pebbles', at(7, 7), ['solid']), ('grass', at(1, 7), []), ('grass-tall', at(3, 7), []),
            ('twig-left', at(9, 7), []), ('twig-right', at(11, 7), []),
            # What is behind a cave.
            ('dark', at(21, 18), []), ('bricks', at(11, 16), []), ('bricks-ivy', at(11, 17), []), ('ivy', at(10, 18), []),
            ('candle', at(17, 20), [])):
        lies = name in ('stones', 'pebbles')
        behind = ((2, into[0], 1), (3, plain[1], 1), (5, into[1], 2), (6, plain[2], 2))
        depths = {rows: [(deeper(picture, tile, layer), 1)] for rows, tile, layer in behind} if lies else None
        terrain(name, 'one', [picture], tags, around if lies else (), depths)
    for name, up in (('spikes', False), ('spikes-top', True)):
        tile = Image.new('RGBA', (T, T), EDGE + (0,))
        picture = props(name)
        tile.paste(picture, (0, 0 if up else T - picture.height))
        terrain(name, 'one', [tile], ['spikes'])
    clips, moving = [], []
    for name, deep in (('water-top', False), ('water', True)):
        first = len(all)
        all.extend(water(deep))
        lines.append(f'terrains.{name} = {{ kind = "one", tiles = [{first}], tags = ["water"] }}')
        clips.append(f'clips.{name} = {{ frames = "{first}-{len(all) - 1}", fps = 8 }}')
        moving.append(f'{first} = "{name}"')
    assert len(all) == LATER
    all.extend(later)
    across = 16
    whole = Image.new('RGBA', (across * T, (len(all) + across - 1) // across * T), EDGE + (0,))
    for i, tile in enumerate(all):
        whole.paste(tile, (i % across * T, i // across * T))
    save(whole, out + '/tiles')
    with open(out + '/tiles.toml', 'w') as text:
        text.write('''\
# Tiles of 16 pixels. `ground` has grass, `earth` has none, for caves, and `temple` is worked stone. They find their edges.
# Slopes: `up`, `down`, with `up-foot`, `down-foot` below. Two tiles long: `up-long-a`, `up-long-b`, with `up-long-foot` and
# `up-long-foot-b` below, `down-long-a`, `down-long-b`, with `down-long-foot-b` and `down-long-foot`. In a cave: `earth-up` ..
# `stones` and `pebbles` lie within the ground. What else lies there comes by itself, by how deep it is: roots below the grass,
# then stones and bones, then darker ground with crystals. It is the `deep` of a terrain.
pixels_per_unit = 16
grid = { size = [16, 16] }
''' + '\n'.join(lines) + f'\nslopes = {{ {", ".join(slopes)} }}\nmoving = {{ {", ".join(moving)} }}\n' + '\n'.join(clips) + '\n')


def strip(file, wide, mirror=False):
    image = Image.open(file).convert('RGBA')
    frames = [image.crop((x, 0, x + wide, image.height)) for x in range(0, image.width, wide)]
    return [ImageOps.mirror(f) if mirror else f for f in frames]


def fox(source, out):
    folder = f'{source}/Characters/Foxy/'
    sheet = Sheet(256)
    count = {}
    for name, path in (('stand', 'idle'), ('run', 'run'), ('climb', 'climb'), ('low', 'crouch'), ('hurt', 'hurt'), ('leap', 'jump'),
                       ('hold', 'Wall Grab'), ('brake', 'Hurt2'), ('dizzy', 'Dizzy'), ('ball', 'Roll'), ('up', 'LookUp'), ('win', 'Victory')):
        frames = strip(f'{folder}{path}/spritesheet.png', 33)
        count[name] = len(frames)
        for i, frame in enumerate(frames):
            sheet.add(f'{name}-{i}', frame, (16, 32))
    all = lambda name: [f'{name}-{i}' for i in range(count[name])]
    sheet.clip('idle', all('stand'), 6)
    sheet.clip('walk', all('run'), 8, more=', events = { 1 = "footstep", 4 = "footstep" }')
    sheet.clip('run', all('run'), 14, more=', events = { 1 = "footstep", 4 = "footstep" }')
    sheet.clip('skid', ['brake-0'], 6, 'once')
    sheet.clip('push', all('run'), 6)
    sheet.clip('crouch', ['low-1', 'low-2'], 3)
    sheet.clip('jump', ['leap-0'], 6, 'once')
    sheet.clip('fall', ['leap-1'], 6)
    sheet.clip('land', ['low-1', 'low-1', 'stand-0'], 20, 'once')
    sheet.clip('flip', all('ball'), 18)
    sheet.clip('climb', all('climb'), 8)
    sheet.clip('wall', all('hold'), 5)
    sheet.clip('swim', ['leap-0', 'leap-1'], 4)
    sheet.clip('dash', all('ball'), 26)
    sheet.clip('strike', all('ball') * 2, 24, 'once', ', events = { 1 = "swing", 2 = "hit", 6 = "cancel" }')
    sheet.clip('hurt', all('hurt') + all('hurt'), 10, 'once')
    sheet.clip('die', all('hurt') * 2 + all('dizzy') * 2 + ['low-1'], 12, 'once')
    sheet.clip('dizzy', all('dizzy'), 10)
    sheet.clip('cheer', ['win-0', 'win-0', 'stand-0'], 5)
    sheet.clip('look', ['up-0'], 6)
    sheet.save(out + '/fox', '''\
# The fox, 1.6 units high. It looks to the right, and its origin is the ground between its feet. Its clips have the names
# of those of `flat/hero`, so that the same movement plays them.
''')


def beasts(source, out):
    puff = strip(f'{source}/Misc/Sunnyland FX/Spritesheets/enemy-deadth.png', 40)[1:]

    def die(sheet, middle):
        for i, frame in enumerate(puff):
            sheet.add(f'puff-{i}', frame, (20, 20 + middle))
        sheet.clip('die', [f'puff-{i}' for i in range(len(puff))] + ['none'], 14, 'once')
        sheet.pictures['none'] = Image.new('RGBA', (1, 1), EDGE + (0,))

    def add(sheet, name, frames, pivot):
        for i, frame in enumerate(frames):
            sheet.add(f'{name}-{i}', edged(frame, light), (pivot[0] + 1, pivot[1] + 1))
        return [f'{name}-{i}' for i in range(len(frames))]
    light = '#7fb4cf'
    sheet = Sheet(192)
    run = add(sheet, 'run', strip(f'{source}/Characters/Opossum/spritesheet.png', 36, True), (18, 28))
    sheet.clip('idle', [run[1]], 4)
    sheet.clip('walk', run, 10)
    sheet.clip('hurt', [run[3], run[3]], 8, 'once')
    die(sheet, 9)
    sheet.save(out + '/opossum', '# An opossum. It runs, and `die` is a cloud. It looks to the right, and its origin is the ground.\n')
    light = '#a994c4'
    sheet = Sheet(192)
    fly = add(sheet, 'fly', strip(f'{source}/Characters/eagle/Spritesheets/eagle-attack.png', 40, True), (20, 20))
    sheet.clip('idle', fly, 8)
    sheet.clip('walk', fly, 10)
    sheet.clip('strike', [fly[2]], 8, 'once', ', events = { 0 = "hit" }')
    sheet.clip('hurt', [fly[3], fly[3]], 8, 'once')
    die(sheet, 0)
    sheet.save(out + '/eagle', '# An eagle. `strike` is a dive with folded wings. It looks to the right, and its origin is its middle.\n')
    light = '#86c94f'
    sheet = Sheet(192)
    sit = add(sheet, 'sit', strip(f'{source}/Characters/frog/Spritesheets/frog-idle.png', 35, True), (17, 27))
    leap = add(sheet, 'leap', strip(f'{source}/Characters/frog/Spritesheets/frog-jump.png', 35, True), (17, 27))
    sheet.clip('idle', [sit[0]] * 8 + [sit[1], sit[2], sit[2], sit[3]], 8)
    sheet.clip('walk', [leap[0]] * 3 + [leap[1]] * 2 + [leap[2]] * 2 + [leap[0]], 8)
    sheet.clip('jump', [leap[0], leap[1]], 12, 'once')
    sheet.clip('fall', [leap[2]], 8)
    sheet.clip('land', [leap[0]], 8, 'once')
    sheet.clip('hurt', [leap[2], leap[2]], 8, 'once')
    die(sheet, 10)
    sheet.save(out + '/frog', '# A frog that blows up its throat, and leaps. It looks to the right, and its origin is the ground.\n')


def things(source, out):
    sheet = Sheet(512)
    for name, ours in (('tree', 'tree'), ('pine', 'pine'), ('palm', 'palm'), ('bush', 'bush'), ('rock', 'rock'), ('rock-1', 'rocks'),
                       ('rock-2', 'rocks-green'), ('shrooms', 'mushrooms'), ('skulls', 'skulls'), ('spike-skull', 'skull-spikes'),
                       ('house', 'house'), ('wooden-house', 'house-wood'), ('straw-house', 'house-straw'), ('plant-house', 'house-grass'),
                       ('tree-house', 'house-tree'), ('door', 'door'), ('door-opened', 'door-open'), ('sign', 'sign'),
                       ('crank-up', 'crank-up'), ('crank-down', 'crank-down'), ('platform-long', 'platform'), ('big-crate', 'crate-big'),
                       ('block-big', 'block-big'), ('face-block', 'face')):
        picture = Image.open(f'{source}/environment/Props/{name}.png').convert('RGBA')
        sheet.add(ours, picture, (picture.width // 2, picture.height))
    for name, file, wide, fps in (('gem', 'items/Spritesheets/gem', 15, 10), ('cherry', 'items/Spritesheets/cherry', 21, 10)):
        frames = strip(f'{source}/Misc/Sunnyland {file}.png', wide)
        for i, frame in enumerate(frames):
            sheet.add(f'{name}-{i}', frame, (wide // 2, frame.height // 2))
        order = list(range(len(frames)))
        order = order + order[-2:0:-1] if name == 'cherry' else order
        sheet.clip(name, [f'{name}-{i}' for i in order], fps)
    frames = [spark(i) for i in range(6)]
    for i, frame in enumerate(frames):
        sheet.add(f'spark-{i}', frame, (11, 11))
    sheet.pictures['none'] = Image.new('RGBA', (1, 1), EDGE + (0,))
    sheet.clip('spark', [f'spark-{i}' for i in range(len(frames))] + ['none'], 20, 'once')
    sheet.save(out + '/things', '''\
# Trees, houses, doors and what else stands in a level: their origin is the ground. A sprite shows one by its name, as in
# `sprite = { image = "sprites/pixel/things.webp", frame = "tree" }`. `gem`, `cherry` and `spark` are clips.
''')


def back(source, out):
    sky = Image.open(f'{source}/environment/Background/back.png').convert('RGBA')
    jungle = clear(Image.open(f'{source}/environment/Background/middle.png'))
    whole = Image.new('RGBA', (384, 440), EDGE + (0,))
    whole.paste(sky.crop((0, 0, 384, 200)), (0, 0))
    whole.paste(jungle.crop((0, 0, 176, 240)), (0, 200))
    save(whole, out + '/back')
    with open(out + '/back.toml', 'w') as text:
        text.write('''\
# Clouds over the sea, and the jungle before them. Both go on at their sides, and below them is the colour of their lower end.
pixels_per_unit = 16
pivot = [0.5, 0]

[frames]
sky = [0, 0, 384, 200]
jungle = [0, 200, 176, 240]
''')


if __name__ == '__main__':
    source, out = sys.argv[1:3]
    os.makedirs(out, exist_ok=True)
    tiles(source, out)
    fox(source, out)
    beasts(source, out)
    things(source, out)
    back(source, out)
