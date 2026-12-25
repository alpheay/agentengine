"""The night of the same world, and what gives light in it: `python3 night.py ../assets/sprites/pixel`.

Sky and jungle are those of `back.webp` in a palette of the night, so the day and the night have the same pixels. Moon,
stars, lamps, fire and the door that opens are drawn here in the colours of the pack. Writes `night.webp`, `night.toml`.
"""
import os
import random
import re
import sys

from PIL import Image

OUT = sys.argv[1]
INK = '#322c43'
STONE = ['#4a4263', '#6d6488', '#9a93b5']
WOOD = ['#6b3f56', '#964b3f', '#b8683f', '#df9b57']
GLOW = ['#b8513f', '#e0793f', '#f7b04a', '#ffdf7a', '#fff6c9']


def rgb(text):
    return tuple(int(text[i:i + 2], 16) for i in (1, 3, 5))


def mixed(ramp, at):
    """A colour of a ramp, without anything in between: it is pixel art."""
    return rgb(ramp[max(0, min(len(ramp) - 1, int(at * len(ramp))))])


def light(pixel):
    r, g, b = pixel[:3]
    return (0.3 * r + 0.59 * g + 0.11 * b) / 255


def recoloured(image, ramp, low, high):
    out = Image.new('RGBA', image.size)
    for y in range(image.height):
        for x in range(image.width):
            pixel = image.getpixel((x, y))
            if pixel[3] > 127:
                out.putpixel((x, y), mixed(ramp, (light(pixel) - low) / (high - low)) + (255,))
    return out


class Drawn:
    """A small picture from rows of letters."""

    def __new__(cls, rows, colours):
        rows = [row for row in rows.strip('\n').split('\n')]
        out = Image.new('RGBA', (max(map(len, rows)), len(rows)))
        for y, row in enumerate(rows):
            for x, letter in enumerate(row):
                if letter in colours:
                    out.putpixel((x, y), rgb(colours[letter]) + (255,))
        return out


back = Image.open(os.path.join(OUT, 'back.webp')).convert('RGBA')
sky = back.crop((0, 0, 384, 200))
jungle = back.crop((0, 200, 176, 440))
plain = sky.getpixel((0, 0))[:3]
SKY = ['#10183c', '#10183c', '#141f49', '#192757', '#213265', '#2b4076']
night = recoloured(sky, SKY, 0.62, 0.97)
top = rgb(SKY[0])
sea = next(y for y in range(60, 200) if light(sky.getpixel((3, y))) < 0.80 and y > 100)
for y in range(200):
    for x in range(384):
        here = sky.getpixel((x, y))
        if y < sea and here[:3] == plain:
            night.putpixel((x, y), top + (255,))
        elif y >= sea:
            # The sea is darker than the sky, and the crests catch a little of the moon.
            value = light(here)
            night.putpixel((x, y), mixed(['#0c1638', '#101f49', '#1a3163', '#3d5c96'], (value - 0.62) / 0.28) + (255,))
chance = random.Random(7)
for _ in range(120):
    x, y = chance.randrange(384), chance.randrange(0, sea - 14)
    if night.getpixel((x, y))[:3] == top:
        night.putpixel((x, y), rgb(chance.choice(['#8fa3dc', '#8fa3dc', '#c9d6ff', '#5a6cab'])) + (255,))
for x, y in ((40, 12), (131, 30), (222, 9), (305, 24), (352, 47)):
    for dx, dy, colour in ((0, 0, '#ffffff'), (1, 0, '#6f82c2'), (-1, 0, '#6f82c2'), (0, 1, '#6f82c2'), (0, -1, '#6f82c2')):
        night.putpixel((x + dx, y + dy), rgb(colour) + (255,))
dark = recoloured(jungle, ['#0c152e', '#10203c', '#16304f', '#1e4060', '#2a5470'], 0.20, 0.62)

# The moon, with a ring of single pixels around it in place of a soft one.
moon = Image.new('RGBA', (56, 56))
for y in range(56):
    for x in range(56):
        dx, dy = x - 27.5, y - 27.5
        far = (dx * dx + dy * dy) ** 0.5
        if far < 15:
            shade = '#dfe8ff' if dx - dy * 0.6 > -9 or far < 11 else '#b9c8f2'
            for cx, cy, size in ((-5, -5, 3.4), (6, 3, 4.4), (-4, 7, 2.4), (5, -8, 1.8), (-9, 2, 1.6)):
                if (dx - cx) ** 2 + (dy - cy) ** 2 < size * size:
                    shade = '#b9c8f2'
            moon.putpixel((x, y), rgb(shade) + (255,))
        elif far < 27 and (x + y) % 2 == 0 and (far < 20 or (x % 4 == 0 and y % 2 == 0) or far < 23 and x % 2 == 0):
            moon.putpixel((x, y), rgb('#2b4076') + (255,))

LAMP = {'k': INK, 's': STONE[0], 'S': STONE[1], 'l': STONE[2], 'a': GLOW[2], 'b': GLOW[3], 'c': GLOW[4], 'o': WOOD[2], 'O': WOOD[3]}
OUT_LAMP = {**LAMP, 'a': '#3b4a78', 'b': '#4c5e90', 'c': '#5e72a6'}
POST = '''
.....kk.....
....kOOk....
...kOooOk...
..kOooooOk..
.kkkkkkkkkk.
..kabccbak..
..kabccbak..
..kabccbak..
..kbccccbk..
..kabccbak..
..kkkkkkkk..
...kOooOk...
....kssk....
....kSsk....
....kSsk....
....kSsk....
....kSsk....
....kSsk....
....kSsk....
...kklskk...
....kSsk....
....kSsk....
....kSsk....
....kSsk....
....kSsk....
....kSsk....
....kSsk....
....kSsk....
...kSSssk...
..kSllSssk..
.kSlSSSsssk.
.kkkkkkkkkk.
'''
LANTERN = '''
...kk...
..k..k..
..kkkk..
.kOooOk.
kkkkkkkk
.kabbak.
.kbccbk.
.kbccbk.
.kabbak.
kkkkkkkk
.kOooOk.
..kkkk..
'''
# Links of light stone with a dark edge, so that it can be seen before a wall too.
CHAIN = '\n'.join(['..kllk..', '.klkklk.', '.klkklk.', '..kllk..', '..kSSk..', '..kSSk..'] * 2) + '\n'
BOWL = '''
kk........................kk
kOkkkkkkkkkkkkkkkkkkkkkkkkOk
kOOoooooooooooooooooooooooOk
.kOoooooooooooooooooooooook.
..kkoooooooooooooooooookkk..
....kkkkoooooooooookkkk.....
........kkkkkkkkkkkk........
..........kSssssk...........
..........kSssssk...........
..........kSssssk...........
.........kkSssssskk.........
........kSSSSssssssk........
.......kSlSSSSssssssk.......
.......kkkkkkkkkkkkkk.......
'''
KEY = '''
.kkkk.........
kOccOkkkkkkkk.
kckkcOOOOOOOOk
kckkcoookOkOok
kOccOkkkkokokk
.kkkk...k.k...
'''


def flame(number, wide=14, high=20):
    """A tongue of fire in five colours, that leans to and fro."""
    out = Image.new('RGBA', (wide, high))
    lean = [0, 1.2, 0.3, -1.1][number]
    tip = [0, 2, 1, 3][number]
    for y in range(tip, high):
        up = (high - 1 - y) / (high - 1 - tip)
        half = (wide * 0.5 - 0.4) * (min(1, (up + 0.12) * 3.2) if up < 0.3 else (1 - (up - 0.3) / 0.7) ** 0.8)
        middle = wide / 2 - 0.5 + lean * up * up * 2.4
        for x in range(wide):
            off = abs(x - middle)
            if off <= half:
                heat = (1 - off / max(half, 0.6)) * (1 - up * 0.75)
                out.putpixel((x, y), rgb(GLOW[1 if heat < 0.18 else 2 if heat < 0.4 else 3 if heat < 0.62 else 4]) + (255,))
    for x, y in ((3, 1), (10, 4), (11, 0), (2, 5)):
        if (x + number) % 2 == 0:
            out.putpixel((x, max(0, y - number % 2)), rgb(GLOW[2]) + (255,))
    return out


# The door: its leaf swings away, and behind it is a warm room.
things = Image.open(os.path.join(OUT, 'things.webp')).convert('RGBA')
with open(os.path.join(OUT, 'things.toml')) as file:
    x, y, wide, high = map(int, re.search(r'^door = \[(\d+), (\d+), (\d+), (\d+)\]', file.read(), re.M).groups())
shut = things.crop((x, y, x + wide, y + high))


def door(open_by):
    """The frame of the door with its leaf turned: from 0 for shut to 1."""
    out = shut.copy()
    left, right, high, low = 3, 18, 3, 32
    for y in range(high, low):
        for x in range(left, right + 1):
            # Bright at the ground and in the middle, where the lamp of that room is.
            off = abs(x - 10.5) / 8
            up = (y - high) / (low - high)
            heat = 0.95 - off * 0.42 - abs(up - 0.55) * 0.75
            step = heat * 5
            pick = int(step) + (1 if step % 1 > 0.5 and (x + y) % 2 == 0 else 0)
            out.putpixel((x, y), rgb(GLOW[max(0, min(4, pick))]) + (255,))
    leaf = shut.crop((left, high, right + 1, low))
    wide = max(3, round(leaf.width * (1 - open_by * 0.78)))
    small = leaf.resize((wide, leaf.height), Image.NEAREST)
    # It stands against the light, so it is a little darker the farther it is open.
    for y in range(small.height):
        for x in range(small.width):
            r, g, b, a = small.getpixel((x, y))
            dim = 1 - 0.35 * open_by
            small.putpixel((x, y), (int(r * dim), int(g * dim), int(b * dim), a))
    out.paste(small, (right + 1 - wide, high))
    for y in range(high, low):
        if wide < leaf.width:
            out.putpixel((right - wide, y), rgb(INK) + (255,))
    return out


frames = {'sky': night, 'jungle': dark, 'moon': moon}
frames.update({'lamp': Drawn(POST, LAMP), 'lamp-out': Drawn(POST, OUT_LAMP)})
frames.update({'lantern': Drawn(LANTERN, LAMP), 'lantern-out': Drawn(LANTERN, OUT_LAMP)})
frames.update({'hanging': Drawn(CHAIN + LANTERN.strip('\n'), LAMP), 'bowl': Drawn(BOWL, LAMP), 'key': Drawn(KEY, LAMP)})
frames.update({f'flame-{i}': flame(i) for i in range(4)})
frames.update({'door': shut, 'door-1': door(0.3), 'door-2': door(0.65), 'door-3': door(0.9), 'door-open': door(1)})

side = 400
places, x, y, row = {}, 0, 0, 0
for name, image in sorted(frames.items(), key=lambda one: -one[1].height):
    if x + image.width > side:
        x, y, row = 0, y + row + 1, 0
    # Two pictures that repeat need no room between them.
    places[name] = (x, y, image.width, image.height)
    x, row = x + image.width + 1, max(row, image.height)
sheet = Image.new('RGBA', (side, y + row), rgb(INK) + (0,))
for name, (x, y, *_) in places.items():
    sheet.paste(frames[name], (x, y))
sheet.save(os.path.join(OUT, 'night.webp'), lossless=True, quality=100, method=6, exact=True)

middle = {'moon', 'lantern', 'lantern-out', 'key'}
with open(os.path.join(OUT, 'night.toml'), 'w') as file:
    file.write('''# The night: the sky and the jungle of `back.webp` in its colours, a moon, and what gives light. `lamp`, `bowl`, `flame-0` and
# the door stand on their origin, `hanging` hangs from it, and that of all others is their middle.
# `flame` and `door-opens` are clips. Drawn by art/night.py.
pixels_per_unit = 16
pivot = [0.5, 0]

clips.flame = { frames = ["flame-0", "flame-1", "flame-2", "flame-3"], fps = 9, mode = "loop" }
clips.door-opens = { frames = ["door", "door-1", "door-2", "door-3", "door-open"], fps = 12, mode = "once" }

[frames]
''')
    for name in sorted(places):
        file.write(f'{name} = {list(places[name])}\n')
    file.write('\n[pivots]\nhanging = [0.5, 1]\n')
    for name in sorted(middle):
        file.write(f'{name} = [0.5, 0.5]\n')
print(sheet.size, os.path.getsize(os.path.join(OUT, 'night.webp')))
