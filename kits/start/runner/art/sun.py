"""The sun: `python3 sun.py GAME`, with the folder of the game. Two colours, and a glow that ends in single dots, as the moon
of `flat/pixel-platformer` has it.
"""
import sys

from PIL import Image

SIZE, MIDDLE = 44, 21.5
RINGS = [(12.6, (255, 246, 196, 255)), (16.2, (255, 228, 120, 255)), (19.2, (255, 236, 150, 110))]

sun = Image.new('RGBA', (SIZE, SIZE))
for y in range(SIZE):
    for x in range(SIZE):
        far = ((x - MIDDLE) ** 2 + (y - MIDDLE) ** 2) ** .5
        colour = next((colour for edge, colour in RINGS if far < edge), None)
        if colour is None and far < 22 and (x + y) % 2 == 0:
            colour = (255, 236, 150, 90)
        if colour:
            sun.putpixel((x, y), colour)
sun.save(f'{sys.argv[1]}/assets/sprites/run/sun.png', optimize=True)
