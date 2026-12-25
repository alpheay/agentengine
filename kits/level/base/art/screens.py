"""Draws what the screens of the base show: assets/textures/base-screen-*.webp. Needs Pillow. Made from nothing.

    python3 -I kits/level/base/art/screens.py

They are pictures of light alone, for `emission_texture`, so that `emission` gives them any color.
"""
import pathlib
import random
from PIL import Image, ImageDraw

OUT = pathlib.Path(__file__).resolve().parents[1] / "assets/textures"
WIDE, HIGH, FINE = 128, 64, 4


def sheet():
    picture = Image.new("L", (WIDE * FINE, HIGH * FINE), 26)
    draw = ImageDraw.Draw(picture)
    for x in range(0, WIDE, 8):
        draw.line([(x * FINE, 0), (x * FINE, HIGH * FINE)], fill=34, width=2)
    for y in range(0, HIGH, 8):
        draw.line([(0, y * FINE), (WIDE * FINE, y * FINE)], fill=34, width=2)

    def box(x, y, wide, high, light):
        draw.rectangle([x * FINE, y * FINE, (x + wide) * FINE - 1, (y + high) * FINE - 1], fill=light)

    return picture, draw, box


def text(dice):
    picture, _, box = sheet()
    box(6, 5, 40, 5, 255)
    for i in range(6):
        x = 6 + 4 * dice.choice([0, 0, 1, 2])
        for _ in range(dice.randint(2, 5)):
            wide = dice.randint(5, 18)
            box(x, 15 + 7 * i, wide, 3, dice.choice([120, 170, 220]))
            x += wide + 4
    box(92, 5, 30, 24, 70)
    for i in range(6):
        high = dice.randint(4, 20)
        box(95 + 4.5 * i, 27 - high, 3, high, 230)
    return picture


def graph(dice):
    picture, draw, box = sheet()
    for light, base, swing in ((110, 40, 10), (255, 30, 16)):
        points, high = [], base
        for x in range(4, 126, 6):
            high = min(56, max(8, high + dice.uniform(-swing, swing) + (base - high) * 0.4))
            points.append((x * FINE, high * FINE))
        draw.line(points, fill=light, width=7, joint="curve")
    box(4, 59, 120, 1.5, 200)
    for i in range(5):
        box(6 + 9 * i, 4, 6, 4, [255, 120, 120, 200, 90][i])
    return picture


def radar(dice):
    picture, draw, box = sheet()
    middle = (34 * FINE, 32 * FINE)
    for far, light in ((26, 230), (17, 130), (8, 130)):
        draw.ellipse([middle[0] - far * FINE, middle[1] - far * FINE, middle[0] + far * FINE, middle[1] + far * FINE], outline=light, width=5)
    draw.pieslice([8 * FINE, 6 * FINE, 60 * FINE, 58 * FINE], 285, 330, fill=90)
    for x, y in ((44, 18), (24, 40), (38, 44)):
        box(x, y, 3, 3, 255)
    for i in range(7):
        box(70, 8 + 7 * i, dice.randint(14, 50), 3.5, dice.choice([130, 190, 255]))
    return picture


for name, draw in (("text", text), ("graph", graph), ("radar", radar)):
    file = OUT / f"base-screen-{name}.webp"
    draw(random.Random(name)).resize((WIDE * 2, HIGH * 2), Image.LANCZOS).convert("RGB").save(file, quality=70, method=6)
    print(file.name, file.stat().st_size)
