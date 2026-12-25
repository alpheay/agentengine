"""Makes the windows of the towers: `python3 art/windows.py game/assets/textures/race`. Only the standard library."""
import random
import struct
import sys
import zlib

SIDE, ROWS = 512, 8


def png(path, pixel):
    rows = b"".join(b"\0" + b"".join(bytes(pixel(x, y)) for x in range(SIDE)) for y in range(SIDE))

    def chunk(name, data):
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))

    head = struct.pack(">IIBBBBB", SIDE, SIDE, 8, 2, 0, 0, 0)
    with open(path, "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


def main(folder):
    luck = random.Random(4)
    warm = [(255, 196, 110), (255, 170, 84), (255, 222, 160), (150, 205, 255)]
    lit = {(x, y): luck.choice(warm) if luck.random() < 0.46 else None for x in range(ROWS) for y in range(ROWS)}
    cell = SIDE // ROWS

    def inside(x, y):
        # Two panes with a bar between them, in a wall.
        a, b = x % cell, y % cell
        return 11 <= a < 53 and 12 <= b < 50 and not 31 <= a < 33

    def wall(x, y):
        if inside(x, y):
            return (52, 60, 78)
        # A ledge below each floor.
        return (150, 152, 160) if y % cell > 58 else (196, 198, 206)

    def light(x, y):
        color = lit[x // cell, y // cell]
        if color is None or not inside(x, y):
            return (0, 0, 0)
        # Brighter where the lamp hangs, and a dark sill.
        share = 1.0 - 0.45 * ((y % cell) - 12) / 38
        return tuple(int(part * share) for part in color)

    png(f"{folder}/windows.png", wall)
    png(f"{folder}/windows-lit.png", light)


main(sys.argv[1])
