"""Makes the sky of the courses in space: `python3 art/nebula.py game/assets/skies/nebula.jpg`. Clouds of light along a
band, and stars. Only the standard library, and `sips` of macOS for the JPEG. It takes a minute."""
import math
import multiprocessing
import random
import struct
import subprocess
import sys
import zlib

WIDE, HIGH = 2048, 1024
luck = random.Random(12)
GRID = 32
VALUES = [luck.random() for _ in range(GRID**3)]


def noise(x, y, z):
    a, b, c = math.floor(x), math.floor(y), math.floor(z)
    x, y, z = x - a, y - b, z - c
    x, y, z = x * x * (3 - 2 * x), y * y * (3 - 2 * y), z * z * (3 - 2 * z)
    a, b, c, a1, b1, c1 = a & 31, (b & 31) * 32, (c & 31) * 1024, (a + 1) & 31, ((b + 1) & 31) * 32, ((c + 1) & 31) * 1024
    v = VALUES
    p = v[a + b + c] + (v[a1 + b + c] - v[a + b + c]) * x
    q = v[a + b1 + c] + (v[a1 + b1 + c] - v[a + b1 + c]) * x
    r = v[a + b + c1] + (v[a1 + b + c1] - v[a + b + c1]) * x
    s = v[a + b1 + c1] + (v[a1 + b1 + c1] - v[a + b1 + c1]) * x
    p, r = p + (q - p) * y, r + (s - r) * y
    return p + (r - p) * z


def clouds(x, y, z, octaves):
    total, size, all_of_it = 0.0, 1.0, 0.0
    for _ in range(octaves):
        total += noise(x, y, z) * size
        all_of_it += size
        size *= 0.52
        x, y, z = x * 2.03 + 5.1, y * 2.03 + 1.7, z * 2.03 + 9.2
    return total / all_of_it


def step(low, high, value):
    value = min(max((value - low) / (high - low), 0.0), 1.0)
    return value * value * (3 - 2 * value)


AXIS = (0.33, 0.84, 0.43)


def row(j):
    up = math.pi * (0.5 - (j + 0.5) / HIGH)
    out = []
    # Half as fine as the picture, which is enough for clouds.
    for i in range(0, WIDE, 2):
        turn = 2 * math.pi * ((i + 1) / WIDE - 0.5)
        x, y, z = math.cos(up) * math.sin(turn), math.sin(up), -math.cos(up) * math.cos(turn)
        warp = clouds(x * 1.7 + 11, y * 1.7, z * 1.7, 3) - 0.5
        off = x * AXIS[0] + y * AXIS[1] + z * AXIS[2] + warp * 0.55
        band = math.exp(-((off / 0.34) ** 2))
        fine = clouds(x * 3.1 + warp * 2, y * 3.1 + 7, z * 3.1, 6)
        other = clouds(x * 1.3 + 20, y * 1.3, z * 1.3 + 3, 3)
        light = step(0.36, 0.78, fine) * (0.16 + 0.95 * band)
        dust = step(0.5, 0.68, clouds(x * 4.3, y * 4.3 + 30, z * 4.3, 5)) * band
        light *= 1 - 0.72 * dust
        hue = step(0.38, 0.62, other)
        # From teal to violet, and gold where it is brightest.
        color = [18 + 116 * hue, 96 - 46 * hue, 128 + 18 * hue]
        light = 1 - math.exp(-1.35 * light)
        hot = step(0.4, 0.85, light) * 0.6
        color = [a + (b - a) * hot for a, b in zip(color, (214, 150, 120))]
        ground = (7 + 6 * band, 9 + 6 * band, 22 + 14 * band)
        out.append([g + c * light * 1.1 for g, c in zip(ground, color)])
    return out


def main(path):
    with multiprocessing.Pool(6) as pool:
        rows = pool.map(row, range(HIGH), 16)
    picture = [[part for i in range(WIDE) for part in line[i // 2]] for line in rows]
    for _ in range(5200):
        # As many everywhere on the ball.
        j = int(math.acos(1 - 2 * luck.random()) / math.pi * HIGH)
        i, bright = luck.randrange(WIDE), 60 + 195 * luck.random() ** 5
        tint = luck.choice([(1, 0.93, 0.82), (0.82, 0.9, 1), (1, 1, 1)])
        for dx, dy, share in [(0, 0, 1), (1, 0, 0.35), (0, 1, 0.35), (1, 1, 0.12)] if bright > 110 else [(0, 0, 1)]:
            if j + dy < HIGH:
                at = (i + dx) % WIDE * 3
                for k in range(3):
                    picture[j + dy][at + k] += bright * share * tint[k]
    data = b"".join(b"\0" + bytes(min(255, int(v)) for v in line) for line in picture)

    def chunk(name, data):
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))

    head = struct.pack(">IIBBBBB", WIDE, HIGH, 8, 2, 0, 0, 0)
    with open(path + ".png", "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(data, 6)) + chunk(b"IEND", b""))
    subprocess.run(["sips", "-s", "format", "jpeg", "-s", "formatOptions", "82", path + ".png", "--out", path], check=True)
    subprocess.run(["rm", path + ".png"], check=True)


if __name__ == "__main__":
    main(sys.argv[1])
