"""The plates of a space ship, from nothing: `hull` for walls and `deck` for floors.

    python3 panel.py OUT      # Writes OUT/hull and OUT/deck: color.webp, normal.jpg, orm.webp

A square of cells is cut into rectangles, around its edges too, so that the picture repeats without a seam. Each
rectangle is a plate with a height. The height gives the normals, and its gaps are dark and rough.
Needs numpy and Pillow.
"""
import os
import sys

import numpy as np
from PIL import Image

SIZE = 2048  # Drawn four times as large as it is saved.


def smooth(t):
    t = np.clip(t, 0, 1)
    return t * t * (3 - 2 * t)


def blur(picture, sigma):
    """Around the edges, in pixels."""
    f = np.fft.fftfreq(SIZE)
    weight = np.exp(-2 * (np.pi * sigma) ** 2 * (f[:, None] ** 2 + f[None, :] ** 2))
    return np.real(np.fft.ifft2(np.fft.fft2(picture) * weight))


def cut(rng, cells, shapes):
    """The plates: x, y, wide and high, in cells."""
    taken = np.zeros((cells, cells), bool)
    plates = []
    for y in range(cells):
        for x in range(cells):
            if taken[y, x]:
                continue
            for w, h in [shapes[i] for i in rng.permutation(len(shapes))] + [(1, 1)]:
                own = np.ix_(np.arange(y, y + h) % cells, np.arange(x, x + w) % cells)
                if not taken[own].any():
                    taken[own] = True
                    plates.append((x, y, w, h))
                    break
    return plates


def make(out, name, seed, cells, shapes, tile, seam, inset):
    """`tile`, `seam` and `inset` are in metres."""
    rng = np.random.default_rng(seed)
    cell, metre = SIZE // cells, SIZE / tile
    yy, xx = np.mgrid[0:SIZE, 0:SIZE] + 0.5
    height, shade = np.zeros((SIZE, SIZE)), np.ones((SIZE, SIZE))
    rough, dark = np.full((SIZE, SIZE), 0.42), np.zeros((SIZE, SIZE))
    for x, y, w, h in cut(rng, cells, shapes):
        # From the middle of the plate, the short way around.
        dx = (xx - (x + w / 2) * cell + SIZE / 2) % SIZE - SIZE / 2
        dy = (yy - (y + h / 2) * cell + SIZE / 2) % SIZE - SIZE / 2
        half_w, half_h = w * cell / 2, h * cell / 2
        # Some have cut corners.
        corner = min(0.10 * metre, min(half_w, half_h) * 0.45) if rng.random() < 0.45 else 0
        edge = np.minimum(half_w - np.abs(dx), half_h - np.abs(dy))
        if corner:
            edge = np.minimum(edge, (half_w + half_h - corner - np.abs(dx) - np.abs(dy)) * 0.7071)
        plate = (np.abs(dx) <= half_w) & (np.abs(dy) <= half_h)

        def darken(value):
            dark[plate] = np.maximum(dark, value)[plate]

        rise = smooth((edge - seam * metre) / (0.012 * metre))
        height[plate] = np.maximum(height, rise * 0.010 + rng.uniform(-0.002, 0.002) * (rise > 0))[plate]
        shade[plate] *= rng.choice([0.86, 0.93, 1.0, 1.0, 1.06])
        rough[plate] += rng.uniform(-0.07, 0.09)
        darken(1 - np.clip((edge - seam * metre) / (0.03 * metre), 0, 1))
        kind = rng.random()
        a, b = half_w - inset * metre, half_h - inset * metre
        if min(a, b) > 0.06 * metre and kind < 0.55:
            # A field sunk into the plate, sometimes with slots for air.
            field = np.minimum(a - np.abs(dx), b - np.abs(dy))
            height -= np.where(plate, smooth(field / (0.010 * metre)) * 0.005, 0)
            darken(0.5 * np.exp(-np.abs(field) / (0.012 * metre)))
            if kind < 0.2 and b > 0.08 * metre:
                count = max(int(2 * b / (0.05 * metre)), 2)
                along = ((dy + b) / (2 * b / count)) % 1
                slots = plate & (np.abs(dx) < a - 0.04 * metre) & (np.abs(dy) < b - 0.015 * metre)
                deep = np.clip(1 - np.abs(along - 0.5) / 0.22, 0, 1)
                height -= np.where(slots, np.minimum(deep * 2, 1) * 0.007, 0)
                dark = np.where(slots, np.maximum(dark, np.minimum(deep * 1.6, 1) * 0.8), dark)
            continue
        for u in (-1, 1):
            for v in (-1, 1):
                # Bolts in the corners.
                off = 0.045 * metre
                away = np.hypot(dx - u * (half_w - off - corner / 2), dy - v * (half_h - off - corner / 2)) / metre
                height += np.where(plate, np.clip((0.011 - away) / 0.004, 0, 1) * 0.0035, 0)
                darken(0.55 * np.exp(-(((away - 0.0125) / 0.0025) ** 2)))

    def noise(sigma):
        z = blur(rng.standard_normal((SIZE, SIZE)), sigma)
        return z / z.std()

    worn = noise(60) * 0.5 + noise(12) * 0.3 + noise(3) * 0.2
    shade *= 1 + 0.035 * worn
    rough += 0.05 * worn + 0.18 * dark
    color = 0.42 * shade[..., None] * np.array([0.97, 1.0, 1.03]) * (1 - 0.72 * dark[..., None])
    right = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / 2 * metre
    down = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / 2 * metre
    normal = np.dstack([-right, down, np.ones((SIZE, SIZE))])
    # Occlusion, roughness, metal.
    orm = np.dstack([1 - 0.6 * dark, np.clip(rough, 0.05, 1), np.full((SIZE, SIZE), 0.5)])

    def small(picture):
        n = SIZE // 4
        return picture.reshape(n, 4, n, 4, 3).mean((1, 3))

    def picture(values):
        return Image.fromarray(np.uint8(np.round(np.clip(values, 0, 1) * 255)))

    color, normal, orm = small(color), small(normal / np.linalg.norm(normal, axis=2, keepdims=True)), small(orm)
    normal /= np.linalg.norm(normal, axis=2, keepdims=True)
    color = np.where(color <= 0.0031308, color * 12.92, 1.055 * color ** (1 / 2.4) - 0.055)
    folder = os.path.join(out, name)
    os.makedirs(folder, exist_ok=True)
    picture(color).save(folder + "/color.webp", quality=88, method=6)
    picture(normal * 0.5 + 0.5).save(folder + "/normal.jpg", quality=88, subsampling=0, optimize=True)
    picture(orm).save(folder + "/orm.webp", quality=85, method=5)


if __name__ == "__main__":
    np.seterr(all="ignore")
    walls = [(2, 2), (3, 2), (2, 3), (4, 2), (2, 1), (1, 2), (3, 1)]
    make(sys.argv[1], "hull", 11, 8, walls, 4.0, 0.006, 0.05)
    make(sys.argv[1], "deck", 5, 4, [(1, 1), (2, 2), (2, 1), (1, 2)], 4.0, 0.007, 0.09)
