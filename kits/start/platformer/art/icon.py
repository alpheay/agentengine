"""The icon of the game: `python3 icon.py GAME`, with the folder of the game. It is put together from its own pictures: the
hero before his ship, in front of the hills.
"""
import re
import sys

from PIL import Image, ImageDraw, ImageFilter

GAME = sys.argv[1]
SIZE = 1024


def cut(sheet, frame):
    with open(f'{GAME}/assets/sprites/{sheet}.toml') as file:
        x, y, wide, high = map(int, re.search(rf'^{frame} = \[(\d+), (\d+), (\d+), (\d+)\]', file.read(), re.M).groups())
    return Image.open(f'{GAME}/assets/sprites/{sheet}.webp').convert('RGBA').crop((x, y, x + wide, y + high))


def put(on, picture, middle, high, turn=0):
    wide = round(picture.width * high / picture.height)
    picture = picture.resize((wide, high), Image.LANCZOS).rotate(turn, Image.BICUBIC, expand=True)
    corner = (middle[0] - picture.width // 2, middle[1] - picture.height // 2)
    shade = Image.new('RGBA', on.size)
    shade.paste((30, 40, 80, 90), (corner[0] + 10, corner[1] + 18), picture.getchannel('A'))
    on.alpha_composite(shade.filter(ImageFilter.GaussianBlur(14)))
    on.alpha_composite(picture, corner) if min(corner) >= 0 else on.paste(picture, corner, picture)


big = Image.new('RGBA', (SIZE * 2, SIZE * 2))
draw = ImageDraw.Draw(big)
for y in range(SIZE * 2):
    part = y / SIZE / 2
    draw.line([(0, y), (SIZE * 2, y)], fill=tuple(round(a + (b - a) * part) for a, b in zip((0x5B, 0x3F, 0xB0), (0x86, 0xCB, 0xFF))) + (255,))
draw.ellipse((300, 260, 1748, 1708), fill=(0xFF, 0xE2, 0x8A, 0x60))
draw.ellipse((480, 440, 1568, 1528), fill=(0xFF, 0xF0, 0xBE, 0x90))
draw.ellipse((-900, 1380, 1500, 3000), fill=(0x3F, 0xBE, 0x7C, 255))
draw.ellipse((500, 1480, 3000, 3300), fill=(0x55, 0xD3, 0x90, 255))
icon = big.resize((SIZE, SIZE), Image.LANCZOS)
ship = Image.new('RGBA', (520, 640))
with open(f'{GAME}/assets/sprites/home/ship.toml') as file:
    text = file.read()
for part in ('engine', 'fin-left', 'fin-right', 'antenna', 'hull', 'nose', 'tank', 'window', 'door'):
    picture = cut('home/ship', part)
    px, py = map(float, re.search(rf'\[pivots\].*^{part} = \[(\S+), (\S+)\]', text, re.M | re.S).groups())
    ship.alpha_composite(picture, (round(260 - px * picture.width), round(630 - (1 - py) * picture.height)))
put(icon, ship.crop(ship.getbbox()), (640, 440), 730, -14)
put(icon, cut('hero/green', 'f134'), (350, 700), 520)
icon.convert('RGB').quantize(255, dither=Image.Dither.NONE).save(f'{GAME}/assets/icon.png', optimize=True)
