#!/usr/bin/env python3
"""Draws all images of the game from text. Run it in the folder of the game: python3 art/draw.py"""
import math, random, struct, zlib
from pathlib import Path

OUT = Path(__file__).parent.parent / "assets"
PALETTE = {
    ".": "#00000000", "k": "#1b1730", "h": "#4b5fa8", "H": "#35437c", "s": "#f4cfa6", "S": "#d79f78",
    "r": "#d8493f", "R": "#97303c", "b": "#5b3d33", "y": "#ffe38a", "Y": "#ffb93b", "o": "#8f6236",
    "w": "#fff6d8", "p": "#8a63c9", "P": "#5d3f97", "q": "#3d2a68", "g": "#8fe388", "G": "#4ba56a",
    "m": "#c9b8e8", "M": "#8f7fc0", "i": "#aab4d0", "I": "#6d779c", "j": "#474f74", "t": "#a4703f",
    "T": "#6e4629", "c": "#7ff0e0", "e": "#ff5d6c",
}


def rgba(text):
    text = text.lstrip("#")
    return tuple(int(text[i:i + 2], 16) for i in range(0, len(text), 2)) + ((255,) if len(text) == 6 else ())


class Picture:
    def __init__(self, width, height):
        self.w, self.h = width, height
        self.data = [(0, 0, 0, 0)] * (width * height)

    def put(self, x, y, color):
        if 0 <= x < self.w and 0 <= y < self.h:
            self.data[y * self.w + x] = rgba(color) if isinstance(color, str) else color

    def get(self, x, y):
        return self.data[y * self.w + x]

    def text(self, rows, x=0, y=0, size=None):
        rows = [row for row in rows.split("\n") if row.strip()]
        if size:
            assert len(rows) == size[1], f"{len(rows)} rows, not {size[1]}"
        for dy, row in enumerate(rows):
            assert not size or len(row) == size[0], f"row {dy} `{row}` has {len(row)} pixels, not {size[0]}"
            for dx, letter in enumerate(row):
                if letter != ".":
                    self.put(x + dx, y + dy, PALETTE[letter])

    def save(self, name):
        raw = b"".join(b"\0" + b"".join(bytes(p) for p in self.data[y * self.w:(y + 1) * self.w]) for y in range(self.h))
        chunk = lambda kind, body: struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
        head = struct.pack(">IIBBBBB", self.w, self.h, 8, 6, 0, 0, 0)
        png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
        OUT.mkdir(exist_ok=True)
        (OUT / name).write_bytes(png)


def strip(name, size, frames):
    """Frames side by side. A frame is one text, or a list of (text, x, y)."""
    picture = Picture(size[0] * len(frames), size[1])
    for i, frame in enumerate(frames):
        if isinstance(frame, str):
            picture.text(frame, i * size[0], 0, size)
        else:
            for text, x, y in frame:
                picture.text(text, i * size[0] + x, y)
    picture.save(name)


# The hero looks to the right. The lantern is held in front.
HEAD = """
...kkkkkk.
..khhhhhhk
.khhhhhhhk
.khHssssSk
.khHskssks
.khHskssks
.kkhssssSk
...kkkkkk.
"""
BODY = """
..kkrrrrrk
.krrrrrrkk
krRrrrrrSS
kRRrrrrkkk
.kRRRRRk..
"""
BODY_BACK = """
.kkkrrrrrk
krrrrrrrkk
kRRrrrrrSS
.kkRrrrkkk
..kRRRRk..
"""
LAMP = """
.oo.
oyyo
oywo
oYyo
.oo.
"""
STAND = """
..kbk.kbk.
..kkk.kkk.
"""
STEP_A = """
.kbk...kbk
.kkk...kk.
"""
STEP_B = """
...kbkbk..
...kkkkk..
"""
STEP_C = """
..kbk.kbk.
.kkk...kk.
"""
JUMP = """
.kbk..kbk.
..kk...kk.
"""
FALL = """
kbk....kbk
kk......kk
"""


def hero(body, legs, bob=0, lean=0, lamp=(10, 9)):
    return [(body, 2, 9 + bob - 1), (HEAD, 2 + lean, 1 + bob), (legs, 2, 14), (LAMP, lamp[0] + 1, lamp[1] + bob)]


strip("hero.png", (16, 16), [
    hero(BODY, STAND, 1), hero(BODY, STAND, 0),                                  # 0, 1 idle
    hero(BODY_BACK, STEP_A, 0), hero(BODY, STEP_B, 1), hero(BODY_BACK, STEP_C, 0), hero(BODY, STEP_B, 1),  # 2-5 run
    hero(BODY, JUMP, 0, 0, (11, 7)), hero(BODY_BACK, FALL, 0, 0, (11, 6)),       # 6 jump, 7 fall
    hero(BODY_BACK, JUMP, 1, 1, (11, 8)),                                        # 8 dash
])

SHADE = """
....kkkkkkk.....
...kpppppppk....
..kppppppppPk...
.kppppppppppPk..
.kpwwppppwwpPk..
.kpwkppppwkpPk..
.kppppppppppPk..
.kpPkwkwkwkPPk..
..kpppppppPPk...
"""
strip("shade.png", (16, 16), [
    [(SHADE, 1, 5), ("..kqk....kqk....\n..kkk....kkk....", 1, 14)],
    [(SHADE, 1, 4), ("...kqk..kqk.....\n...kkk..kkk.....", 1, 13)],
    [(SHADE, 1, 5), ("....kqkkqk......\n....kkkkkk......", 1, 14)],
    [(SHADE, 1, 4), ("...kqk..kqk.....\n...kkk..kkk.....", 1, 13)],
])

MOTH_BODY = """
.k..k.
..kk..
.kmmk.
keMMek
.kmmk.
.kMMk.
..kk..
"""
UP = """
kk............kk
kmkk........kkmk
kmMmkk....kkmMmk
.kmMmmk..kmmMmk.
..kkmmk..kmmkk..
....kk....kk....
"""
FLAT = """
.kkkkk....kkkkk.
kmmMmmk..kmmMmmk
kmMcMmk..kmMcMmk
.kkmmk....kmmkk.
...kk......kk...
"""
DOWN = """
....kk....kk....
..kkmmk..kmmkk..
.kmMmk....kmMmk.
kmMmk......kmMmk
kmkk........kkmk
kk............kk
"""
strip("moth.png", (16, 16), [
    [(UP, 0, 1), (MOTH_BODY, 5, 4)], [(FLAT, 0, 5), (MOTH_BODY, 5, 4)],
    [(DOWN, 0, 7), (MOTH_BODY, 5, 4)], [(FLAT, 0, 5), (MOTH_BODY, 5, 4)],
])

KEY = """
.kkkk...........
kYyyYk..........
kykkyk..........
kykkykkkkkkkk...
kyyyyyyyyyyyyk..
kYkkYkkkkYkYk...
kYYYYk..kYkYk...
.kkkk....k.k....
"""
strip("key.png", (16, 16), [[(KEY, 1, 4)], [(KEY, 1, 4), ("w", 3, 5), ("w", 8, 8)], [(KEY, 1, 4), ("w", 5, 8), ("w", 12, 8)]])

EMBER = """
..Y..
.yyy.
YywyY
.yyy.
..Y..
"""
EMBER_SMALL = """
.....
..y..
.ywy.
..y..
.....
"""
strip("ember.png", (8, 8), [[(EMBER, 1, 1)], [(EMBER_SMALL, 1, 1)]])

SPIKES = """
...i.......i....
...i.......i....
..kii..i..kii...
..kiI..i..kiI..i
..kiI.kii.kiI..i
.kiiI.kiI.kiiI.k
.kiIIkiiI.kiIIkk
.kiIIkiIIkkiIIki
kiiIjkiIIkiiIjki
"""
strip("spikes.png", (16, 16), [[(SPIKES, 0, 7)]])

LIFT = """
kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk
ktttttttttktttttttttttttktttttttttttttktttttttTk
ktTtttTtttktttTttttTttttkttttTttttTtttktTttttTTk
kTTTTTTTTTkTTTTTTTTTTTTTkTTTTTTTTTTTTTkTTTTTTTTk
kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk
.kjIk......................................kjIk.
.kkkk......................................kkkk.
"""
strip("lift.png", (48, 8), [LIFT.strip("\n") + "\n" + "." * 48])

DOOR_ROW = "ktTttTttTttTttTk"
door = ["kkkkkkkkkkkkkkkk"] + [DOOR_ROW] * 5 + ["kjjjjjjjjjjjjjjk", "kjIIIIIIIIIIIIjk"] + [DOOR_ROW] * 16
door += ["kjjjjjjjjjjjjjjk", "kjIIIIIIIIIIIIjk"] + [DOOR_ROW] * 5 + ["kkkkkkkkkkkkkkkk"]
LOCK = """
.kkkkk.
kYYYYYk
kYkkkYk
kYYkYYk
kYYkYYk
kYYYYYk
.kkkkk.
"""
opened = Picture(16 * 4, 32)
for i, lift in enumerate((0, 0, 14, 25)):  # locked, unlocked, half and almost open
    for y in range(32 - lift):
        opened.text(door[y + lift], i * 16, y)
    if i == 0:
        opened.text(LOCK, 5, 13)
opened.save("door.png")

LAMP_POST = """
.....kkkkkk.....
....kIIIIIIk....
.....kkkkkk.....
....k......k....
....k......k....
....k......k....
....k......k....
....k......k....
....kkkkkkkk....
.....kIIIIk.....
......kIjk......
"""
FLAME = ["", "..YY..\n.YyyY.\n.yywy.\n.Yywy.\n..YY..", "..Y...\n.YyY..\n.yywY.\n.yywy.\n..YY.."]
post = [[(LAMP_POST, 0, 3)] + [("kIjk", 6, y) for y in range(14, 29)] + [("..kIIjjk..\n.kIIIIjjk.\n.kkkkkkkk.", 3, 29)] +
        ([(flame, 5, 6)] if flame else []) for flame in FLAME]
strip("lamp.png", (16, 32), post)

HANGING = """
.......kk.......
......k..k......
.....kkkkkk.....
....kIIIIIIk....
....kkkkkkkk....
....kYyyyyYk....
....kyywwyyk....
....kyywwyyk....
....kYyyyyYk....
....kkkkkkkk....
.....kIIIIk.....
......kkkk......
"""
strip("hanging.png", (16, 16), [[("kk\n" * 4, 7, 0), (HANGING, 0, 4)]])

beacon = []
for i in range(4):
    parts = [("k" + "I" * (10 + 2 * (y // 5)) + "j" * 3 + "k", 9 - y // 5 - 1, 22 + y) for y in range(26)]
    parts += [("k" * 22, 5, 21), ("k" + "i" * 20 + "k", 5, 20), ("k" * 22, 5, 19)]
    parts += [("k\nk\nk\nk\nk\nk\nk\nk\nk\nk\nk\nk", 7, 7), ("k\nk\nk\nk\nk\nk\nk\nk\nk\nk\nk\nk", 24, 7)]
    parts += [("....kkkkkkkk....\n..kkIIIIIIIIkk..\nkkIIIIIIIIIIIIkk\nkkkkkkkkkkkkkkkk".replace("kkkkkkkkkkkkkkkk", "kkkkkkkkkkkkkkkk"), 8, 3)]
    if i:
        flames = ["....Y.....\n...YyY....\n..YyyyY...\n.YyywyyY..\n.YywwwyY..\n.YyywyyY..\n..YYYYY...",
                  "...Y......\n..YyY..Y..\n..YyyYyY..\n.YyywwyY..\n.YywwwyY..\n.YyywyyY..\n..YYYYY...",
                  ".....Y....\n.Y..YyY...\n.YyYyyY...\n.YywwyyY..\n.YywwwyY..\n.YyywyyY..\n..YYYYY..."]
        parts += [(flames[i - 1], 11, 11)]
    beacon.append(parts)
strip("beacon.png", (32, 48), beacon)


def shade(color, by):
    return tuple(max(0, min(255, int(c * by))) for c in rgba(color)[:3]) + (255,)


# Tiles. 0-15 stone by its sides (1 up, 2 right, 4 down, 8 left go on), 16-31 the wall behind, then plants.
tiles = Picture(16 * 8, 16 * 5)
dice = random.Random(7)


def bricks(x, y, light, dark, mortar, seed):
    row = y // 5 if y < 15 else 0
    shift = (row * 5) % 16
    column = (x + shift) % 8
    if y % 5 == 4 or column == 7 or y == 15:
        return mortar
    tone = 1 + 0.12 * math.sin(seed + row * 5.1 + ((x + shift) // 8) * 2.3)
    if y % 5 == 0 or column == 0:
        return shade(light, tone)
    return shade(dark, tone * (0.94 if (x * 7 + y * 13 + seed) % 11 == 0 else 1))


for sides in range(16):
    ox, oy = sides % 8 * 16, sides // 8 * 16
    up, right, down, left = (sides & 1, sides & 2, sides & 4, sides & 8)
    for y in range(16):
        for x in range(16):
            color = bricks(x, y, "#7580a8", "#565f88", shade("#383f61", 1), sides)
            if (not left and x == 0) or (not right and x == 15) or (not down and y == 15):
                color = rgba("#1d2036")
            if not up:
                drip = 3 + (x * 5 + sides) % 3 + (1 if x % 5 == 2 else 0)
                if y < drip:
                    color = rgba("#a5e07c" if y == 0 else "#62b56c" if y < 2 else "#3c8258")
                    if (x + y * 3) % 7 == 0 and y:
                        color = rgba("#4c9c60")
                elif y == drip:
                    color = rgba("#262c48")
            tiles.put(ox + x, oy + y, color)
for sides in range(16):
    ox, oy = sides % 8 * 16, 32 + sides // 8 * 16
    for y in range(16):
        for x in range(16):
            color = bricks(x, y, "#39426a", "#2f375b", rgba("#252b4a"), sides + 3)
            # Where the wall ends it has crumbled away.
            ragged = lambda n: 1 + (n * 7 + sides * 3) % 4
            gone = (not sides & 1 and y < ragged(x)) or (not sides & 4 and 15 - y < ragged(x + 5))
            gone = gone or (not sides & 2 and 15 - x < ragged(y + 2)) or (not sides & 8 and x < ragged(y + 9))
            tiles.put(ox + x, oy + y, (0, 0, 0, 0) if gone else color)
# 32 grass, 33 flowers, 34 vine, 35 end of a vine, 36 window, 37 mushroom, 38 bush, 39 bones of a fence
for x in range(16):
    for dy in range(1 + (x * 7) % 5):
        tiles.put(x, 64 + 15 - dy, "#62b56c" if dy > 1 else "#3c8258")
    if x % 5 == 2:
        for dy in range(5 + x % 3):
            tiles.put(16 + x, 64 + 15 - dy, "#3c8258")
        for dx, dy in ((0, 1), (1, 0), (-1, 0), (0, -1)):
            tiles.put(16 + x + dx, 64 + 10 - x % 3 + dy, "#e8a7d8")
        tiles.put(16 + x, 64 + 10 - x % 3, "#fff6d8")
for y in range(16):
    x = 7 + round(1.6 * math.sin(y * math.pi / 8))
    for ox, long in ((32, 16), (48, 11)):
        if y < long:
            tiles.put(ox + x, 64 + y, "#3c8258")
            if y % 4 == 1:
                tiles.text("GG", ox + x + 1, 64 + y)
            if y % 4 == 3:
                tiles.text("GG", ox + x - 2, 64 + y)
for y in range(16):
    for x in range(16):
        far = math.hypot(x - 7.5, max(0, 7 - y))
        if y < 15 and far < 6.5:
            edge = far > 5.2 or y == 14 or x in (7, 8) or y == 8
            tiles.put(64 + x, 64 + y, "#1a1e36" if edge else "#5570b8")
tiles.text("...kkkk...\n..keeeek..\n.keewweek.\n.kewweeek.\n..kkkkkk..\n...kssk...\n...kssk...\n...kkkk...", 80 + 3, 64 + 8)
for x in range(16):
    top = int(8 - 6 * math.sin((x + 0.5) * math.pi / 16) + (x * 5) % 3)
    for y in range(max(0, top + 4), 16):
        tiles.put(96 + x, 64 + y, "#2f6a4d" if (x * 3 + y * 5) % 7 else "#4ba56a")
tiles.text("\n".join(["..kk......kk....", ".ktTk....ktTk..."] + [".ktTk....ktTk...", "kkkkkkkkkkkkkkkk", "tttttttttttttttt", "kkkkkkkkkkkkkkkk"] + [".ktTk....ktTk..."] * 4), 112, 64 + 6)
tiles.save("tiles.png")

# The distance.
sky = Picture(64, 192)
steps = ["#0b1030", "#0f1639", "#141d45", "#1a2652", "#22305f", "#2c3b6c", "#394879", "#495685"]
for y in range(192):
    at = y / 192 * (len(steps) - 1)
    for x in range(64):
        dither = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5][(y % 4) * 4 + x % 4] / 16
        sky.put(x, y, steps[min(len(steps) - 1, int(at + dither))])
sky.save("sky.png")
stars = Picture(256, 128)
for _ in range(90):
    x, y = dice.randrange(256), int(dice.random() ** 1.5 * 128)
    stars.put(x, y, dice.choice(["#c9d6ff", "#8f9fd8", "#6373b4", "#fff6d8"]))
    if dice.random() < 0.08:
        for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            stars.put(x + dx, y + dy, "#6373b4")
stars.save("stars.png")
moon = Picture(40, 40)
for y in range(40):
    for x in range(40):
        far = math.hypot(x - 19.5, y - 19.5)
        if far < 15:
            crater = any(math.hypot(x - cx, y - cy) < r for cx, cy, r in ((14, 14, 3.2), (25, 20, 4.2), (17, 27, 2.6), (24, 10, 1.8)))
            moon.put(x, y, "#d9dcc0" if crater else "#fbf7da" if x + y < 46 else "#e9e8cb")
        elif far < 19.5:
            moon.put(x, y, (251, 247, 218, 34 if far < 17 else 16))
moon.save("moon.png")


def hills(name, height, top, color, light, waves, trees, seed):
    width, picture, chance = 512, Picture(512, height), random.Random(seed)
    tops = [top - sum(a * math.sin(2 * math.pi * n * x / width + p) for a, n, p in waves) for x in range(width)]
    for x in range(width):
        for y in range(int(tops[x]), height):
            picture.put(x, y, light if y - int(tops[x]) < 1 else color)
    for _ in range(trees):
        x, tall = chance.randrange(width), chance.randrange(12, 26)
        ground = int(tops[x]) + 2
        for dy in range(tall):
            wide = int((dy % 7) * 0.7 + dy * 0.18)
            for dx in range(-wide, wide + 1):
                if ground - tall + dy >= 0:
                    picture.put((x + dx) % width, ground - tall + dy, light if dx == wide and dy % 7 > 4 else color)
    picture.save(name)


hills("hills.png", 128, 40, "#1d2850", "#2a3866", [(9, 2, 0.4), (6, 5, 2.0), (3, 11, 1.0)], 0, 1)
hills("trees.png", 208, 47, "#121a38", "#1d2850", [(6, 3, 1.4), (4, 7, 0.2)], 60, 2)
print("drawn:", *sorted(path.name for path in OUT.glob("*.png")))
