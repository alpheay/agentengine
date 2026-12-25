"""The icon of the game: `python3 icon.py GAME`, with the folder of the game. It is put together from its own pictures: the
fox before the sun that comes up.
"""
import re
import sys

from PIL import Image, ImageDraw

GAME = sys.argv[1]
SIZE = 64


def cut(file, frame):
    with open(f'{GAME}/assets/sprites/pixel/{file}.toml') as text:
        x, y, wide, high = map(int, re.search(rf'^{frame} = \[(\d+), (\d+), (\d+), (\d+)\]', text.read(), re.M).groups())
    return Image.open(f'{GAME}/assets/sprites/pixel/{file}.webp').convert('RGBA').crop((x, y, x + wide, y + high))


icon = Image.new('RGBA', (SIZE, SIZE))
draw = ImageDraw.Draw(icon)
BANDS = [(0, 0x5A3A8C), (10, 0x8A4A9C), (19, 0xC85F94), (27, 0xF0826E), (34, 0xFFB061), (41, 0xFFD67A)]
for top, colour in BANDS:
    draw.rectangle((0, top, SIZE, SIZE), fill=(colour >> 16, colour >> 8 & 255, colour & 255, 255))
sun = Image.open(f'{GAME}/assets/sprites/run/sun.png').convert('RGBA').resize((88, 88), Image.NEAREST)
icon.alpha_composite(sun.crop((12, 12, 76, 60)), (0, 6))
jungle = cut('back', 'jungle')
dark = Image.new('RGBA', jungle.size, (0x5B, 0x2E, 0x6B, 255))
hill = Image.composite(dark, Image.new('RGBA', jungle.size), jungle.getchannel('A')).resize((88, 120), Image.NEAREST)
icon.alpha_composite(hill.crop((0, 0, 64, 40)), (0, 40))
draw.rectangle((0, 54, SIZE, SIZE), fill=(0x4B, 0x2B, 0x4A, 255))
draw.rectangle((0, 53, SIZE, 54), fill=(0xA8, 0xE0, 0x4A, 255))
draw.rectangle((0, 55, SIZE, 56), fill=(0x4F, 0xA8, 0x3C, 255))
fox = cut('fox', 'run-2')
fox = fox.resize((fox.width * 2, fox.height * 2), Image.NEAREST)
icon.alpha_composite(fox, (14, 53 - fox.height))
icon.resize((1024, 1024), Image.NEAREST).convert('RGB').quantize(64, dither=Image.Dither.NONE).save(
    f'{GAME}/assets/icon.png', optimize=True)
