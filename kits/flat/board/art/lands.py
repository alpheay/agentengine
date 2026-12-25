"""Tiles of a board, hexagons and squares, as thick as cardboard: `python3 lands.py OUT`. Drawn here from nothing: the
ground with a soft noise, a rim that catches the light, a side below, and on it what the land is made of.
"""
import math
import os
import random
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

WIDE = 160              # Units of the drawing for a tile.
FINE = 5                # Pixels for each while it is drawn.
SMALL = 4               # So many of them become one of the picture, which has 200 for a tile.
SIDE = 20               # How thick it is, in units.
RIM = 5.
GAP = 2                 # Pixels between the tiles in the picture.


def rgb(text):
    return np.array([int(text[k:k + 2], 16) for k in (1, 3, 5)], float)


def noise(shape, cell, seed, stretch=(1., 1.)):
    """A soft noise from -1 to 1."""
    rng = np.random.RandomState(seed)
    h, w = shape
    out, weight = np.zeros(shape), 0.
    for octave in range(3):
        size = cell / 2 ** octave
        gw, gh = int(w / size / stretch[0]) + 3, int(h / size / stretch[1]) + 3
        grid = Image.fromarray((rng.rand(gh, gw) * 255).astype('uint8'))
        big = grid.resize((round(gw * size * stretch[0]), round(gh * size * stretch[1])), Image.BICUBIC)
        out += (np.asarray(big, float)[:h, :w] / 127.5 - 1) / 2 ** octave
        weight += 1 / 2 ** octave
    return out / weight * 1.6


class Tile:
    """All places are in units, from the upper left corner of what is seen from above."""

    def __init__(self, shape, seed):
        self.shape = shape
        self.high = 184 if shape == 'hexagon' else WIDE
        self.size = (WIDE * FINE, (self.high + SIDE) * FINE)
        self.seed = seed
        self.random = random.Random(f'{seed}')
        self.top = self.mask(0)
        self.image = None

    def outline(self, less=0.):
        """The corners of the tile, `less` pixels further in."""
        w, h = WIDE / 2, self.high / 2
        if self.shape == 'hexagon':
            r = h - 1 - less / math.cos(math.pi / 6)
            return [(w + r * math.sin(math.radians(60 * i)), h - r * math.cos(math.radians(60 * i))) for i in range(6)]
        a, b = 1 + less, WIDE - 1 - less
        return [(a, a), (b, a), (b, b), (a, b)]

    def mask(self, less, down=0.):
        """With round corners."""
        mask = Image.new('L', self.size, 0)
        ImageDraw.Draw(mask).polygon([(x * FINE, (y + down) * FINE) for x, y in self.outline(less)], fill=255)
        soft = mask.filter(ImageFilter.GaussianBlur(4.2 * FINE))
        return Image.fromarray(np.where(np.asarray(soft) > 118, 255, 0).astype('uint8'))

    def ground(self, colour, side, rough=.05, cell=34, shade=.10):
        w, h = self.size
        y, x = np.mgrid[0:h, 0:w] / FINE
        light = 1 + shade * (1 - 2 * (x / WIDE * .35 + y / self.high * .65)) + rough * noise((h, w), cell * FINE, self.seed)
        self.paint = np.clip(rgb(colour) * light[..., None], 0, 255)
        self.side = rgb(side)
        self.image = Image.fromarray(self.paint.astype('uint8'))
        return self

    def layer(self, draw, colour, alpha=1., blur=0.):
        """What `draw(pen)` paints with 255 gets the colour."""
        mask = Image.new('L', self.size, 0)
        draw(ImageDraw.Draw(mask))
        if blur:
            mask = mask.filter(ImageFilter.GaussianBlur(blur * FINE))
        if alpha < 1:
            mask = mask.point(lambda v: round(v * alpha))
        self.image.paste(tuple(int(c) for c in rgb(colour)), (0, 0), mask)

    def shape_of(self, points, colour, alpha=1., blur=0.):
        points = [(x * FINE, y * FINE) for x, y in points]
        self.layer(lambda pen: pen.polygon(points, fill=255), colour, alpha, blur)

    def disc(self, x, y, rx, ry, colour, alpha=1., blur=0.):
        box = [(x - rx) * FINE, (y - ry) * FINE, (x + rx) * FINE, (y + ry) * FINE]
        self.layer(lambda pen: pen.ellipse(box, fill=255), colour, alpha, blur)

    def line(self, points, wide, colour, alpha=1.):
        def draw(pen):
            pen.line([(x * FINE, y * FINE) for x, y in points], fill=255, width=max(1, round(wide * FINE)), joint='curve')
            for x, y in (points[0], points[-1]):
                r = wide / 2 * FINE
                pen.ellipse([x * FINE - r, y * FINE - r, x * FINE + r, y * FINE + r], fill=255)
        self.layer(draw, colour, alpha)

    def places(self, count, apart, edge=26., middle=0.):
        """Places on the tile, some way from each other, from back to front. `middle` pixels around the middle stay free."""
        inside = np.asarray(self.mask(edge))
        out, tries = [], 0
        while len(out) < count and tries < 4000:
            tries += 1
            x, y = self.random.uniform(0, WIDE), self.random.uniform(0, self.high)
            if not inside[min(int(y * FINE), self.size[1] - 1), min(int(x * FINE), self.size[0] - 1)]:
                continue
            if math.hypot(x - WIDE / 2, y - self.high / 2) < middle:
                continue
            if all(math.hypot(x - a, (y - b) * 1.25) >= apart for a, b in out):
                out.append((x, y))
        return sorted(out, key=lambda p: p[1])

    def finish(self):
        """With its rim, its side, and small."""
        paint = np.asarray(self.image, float)
        top = np.asarray(self.top, float) / 255
        # How far the rim is turned to the light, from the slope of a soft mask.
        soft = np.asarray(self.top.filter(ImageFilter.GaussianBlur(RIM * FINE * .55)), float) / 255
        gy, gx = np.gradient(soft)
        turned = -(gx * -.45 + gy * -.9) * FINE * 5.2
        near = np.clip((1 - soft) * 2, 0, 1)
        paint = paint * (1 + np.clip(-turned, -.34, .42) * near)[..., None]
        paint = np.clip(paint + np.clip(-turned, 0, 1)[..., None] * near[..., None] * 26, 0, 255)
        # The side is the tile once more, further down, and gets darker below.
        body = np.asarray(self.mask(0, 0.), float) / 255
        for step in range(1, SIDE * FINE + 1):
            body = np.maximum(body, np.roll(np.asarray(self.top, float) / 255, step, 0)) if step % FINE == 0 else body
        h, w = body.shape
        x = np.mgrid[0:h, 0:w][1] / FINE / WIDE
        down = np.zeros(body.shape)
        for step in range(0, SIDE * FINE, FINE):
            down = np.where(np.roll(np.asarray(self.top, float) / 255, step, 0) > .5, down, down + 1)
        side = self.side * (1.06 - .4 * down / SIDE - .16 * (x if self.shape == 'hexagon' else .5))[..., None]
        if self.shape == 'hexagon':     # Two sides are seen, and one of them is in the shade.
            side *= np.where(x < .5, 1.05, .86)[..., None]
        side = np.where((down < 1.5)[..., None], side * .8, side)
        colour = paint * top[..., None] + side * (1 - top[..., None])
        whole = np.concatenate([colour * body[..., None], body[..., None] * 255], 2)
        small = whole.reshape(h // SMALL, SMALL, w // SMALL, SMALL, 4).mean((1, 3))
        share = small[..., 3:] / 255
        out = np.where(share > 0, small[..., :3] / np.maximum(share, 1e-6), self.side)
        return Image.fromarray(np.concatenate([out, share * 255], 2).clip(0, 255).round().astype('uint8'))


def shadow(t, x, y, r, dark):
    t.disc(x + r * .35, y + r * .12, r * 1.15, r * .5, dark, .34, 1.2)


def round_tree(t, x, y, r, colours):
    dark, middle, bright, trunk = colours
    shadow(t, x, y, r, '#16351f')
    t.shape_of([(x - r * .16, y), (x + r * .16, y), (x + r * .12, y - r), (x - r * .12, y - r)], trunk)
    for dx, dy, k in ((-.5, -.95, .62), (.5, -.95, .62), (0, -1.45, .74), (0, -.95, .66)):
        t.disc(x + dx * r, y + dy * r, k * r, k * r, dark)
    for dx, dy, k in ((-.52, -1.05, .5), (.4, -1.05, .5), (-.06, -1.55, .62)):
        t.disc(x + dx * r, y + dy * r, k * r, k * r, middle)
    t.disc(x - .24 * r, y - 1.78 * r, r * .3, r * .26, bright)
    t.disc(x - .66 * r, y - 1.2 * r, r * .2, r * .17, bright)


def fir(t, x, y, r, colours, snow=None):
    dark, middle, bright, trunk = colours
    shadow(t, x, y, r * .9, '#16351f')
    t.shape_of([(x - r * .14, y), (x + r * .14, y), (x + r * .14, y - r * .6), (x - r * .14, y - r * .6)], trunk)
    for i, (low, wide) in enumerate(((.35, .82), (.95, .66), (1.5, .48))):
        peak = low + .95
        t.shape_of([(x - wide * r, y - low * r), (x + wide * r, y - low * r), (x, y - peak * r)], dark)
        t.shape_of([(x - wide * r, y - low * r), (x + wide * r * .1, y - low * r), (x, y - peak * r)], middle)
        if snow:
            k = .55
            t.shape_of([(x - wide * r * k, y - (peak - .95 * k) * r), (x + wide * r * k, y - (peak - .95 * k) * r), (x, y - peak * r)], snow)
        else:
            t.shape_of([(x - wide * r * .75, y - (low + .1) * r), (x - wide * r * .35, y - (low + .1) * r), (x, y - peak * r)], bright, .8)


def tuft(t, x, y, k, colour):
    for dx in (-1, 0, 1):
        t.line([(x + dx * 2.2 * k, y), (x + dx * 4. * k, y - (6 - abs(dx) * 1.6) * k)], 1.7 * k, colour)


def grass(t, n):
    t.ground('#8bc34f', '#8a6a43')
    for x, y in t.places(3, 60, 20):
        t.disc(x, y, 26, 13, '#79b444', .55, 3)
    for x, y in t.places(13, 24, 20):
        tuft(t, x, y, 1., '#5f9c35')
    for x, y in t.places(5 + n * 2, 30, 26):
        c = t.random.choice(['#fff6d8', '#ffd84d', '#f4f8ff'])
        for a in range(5):
            t.disc(x + math.cos(a * 1.257) * 2.3, y + math.sin(a * 1.257) * 2., 1.7, 1.6, c)
        t.disc(x, y, 1.4, 1.3, '#e79a2e')


def forest(t, n):
    t.ground('#5ea650', '#7b5c3c')
    leaves = [('#2f6f3c', '#458f49', '#7cc063', '#6b4a30'), ('#34783a', '#549b48', '#8fcb62', '#6b4a30')]
    for x, y in t.places(8, 24, 20):
        tuft(t, x, y, 1., '#458a3e')
    for i, (x, y) in enumerate(t.places(9 if t.shape == 'hexagon' else 8, 31, 27)):
        if n == 1:
            fir(t, x, y + 12, 17, leaves[i % 2])
        else:
            round_tree(t, x, y + 12, 15.5 + t.random.uniform(-1.5, 1.5), leaves[(i + n) % 2])


def hills(t, n):
    t.ground('#a9bd55', '#80613f')
    ys = [t.high * k for k in ((.42, .56, .72) if n % 2 == 0 else (.40, .60, .73))]
    xs = [.36, .66, .40] if n % 2 == 0 else [.62, .35, .64]
    for i, (x, y) in enumerate(zip(xs, ys)):
        x, r = x * WIDE, 32 + 4 * i
        t.disc(x + 7, y + 2, r * 1.05, 9, '#4c6a26', .35, 1.5)
        hill = lambda k, dx=0., dy=0.: [(x + dx + math.cos(a) * r * k, y + dy - math.sin(a) * r * .84 * k)
                                       for a in np.linspace(0, math.pi, 40)]
        t.shape_of(hill(1.), '#7f9a3c')
        t.shape_of(hill(.93, -1.6, 0), '#93b045')
        t.shape_of(hill(.66, -6, -9), '#abc659', .9, 1.2)
        for k in range(3):
            tuft(t, x + t.random.uniform(-r * .55, r * .55), y - t.random.uniform(4, r * .45), .9, '#6d8a32')


def mountains(t, n):
    t.ground('#9aa3ab', '#5f6670')
    for x, y in t.places(8, 26, 20):
        t.shape_of([(x - 4, y), (x - 1, y - 4), (x + 4, y - 2), (x + 5, y + 1)], '#7c8690')
    peaks = [(.62, .50, 36, 58), (.34, .62, 40, 66), (.68, .75, 34, 46)] if n % 2 == 0 else \
        [(.36, .50, 34, 54), (.64, .66, 42, 72), (.30, .76, 28, 38)]
    for fx, fy, wide, high in peaks:
        x, y = fx * WIDE, fy * t.high
        t.disc(x + 8, y + 1, wide * 1.05, 8, '#3d444c', .35, 1.5)
        top = (x - wide * .06, y - high)
        ridge = [top, (x + wide * .10, y - high * .66), (x - wide * .06, y - high * .36), (x + wide * .14, y)]
        t.shape_of([(x - wide, y), top, (x + wide, y)], '#5a6470')
        t.shape_of([(x - wide, y)] + ridge, '#8d98a4')
        t.shape_of([(x - wide * .78, y - high * .10), (x - wide * .4, y - high * .52), (x - wide * .46, y - high * .16)], '#a5afb9')
        cut = .40
        at = lambda s, k: (top[0] + (x + s * wide - top[0]) * k, top[1] + high * k)
        t.shape_of([top, at(-1, cut), at(-.62, cut * .82), at(-.36, cut * 1.12), at(-.06, cut * .74), at(.10, cut * .74)], '#ffffff')
        t.shape_of([top, at(.10, cut * .74), at(.38, cut * 1.08), at(.66, cut * .8), at(1, cut)], '#c9d6e4')


def water(t, n):
    t.ground('#3f9fdb', '#2a6fa8', .06, 60, .14)
    for x, y in t.places(2, 60, 20):
        t.disc(x, y, 34, 16, '#5db4e8', .6, 6)
    for x, y in t.places(8, 34, 24):
        k = t.random.uniform(.8, 1.15)
        wave = [(x + s * 13 * k, y - math.sin((s + 1) * math.pi) * 2.6 * k) for s in np.linspace(-1, 1, 24)]
        t.line([(a, b + 2.4) for a, b in wave], 2., '#2c83c2', .7)
        t.line(wave, 2.4, '#d3f0ff', .95)
    if n == 1:
        x, y = WIDE * .5, t.high * .52
        t.shape_of([(x - 15, y + 5), (x - 9, y - 9), (x + 2, y - 13), (x + 11, y - 5), (x + 15, y + 5)], '#6f7f8c')
        t.shape_of([(x - 15, y + 5), (x - 9, y - 9), (x + 2, y - 13), (x - 2, y + 5)], '#9fb0bc')
        t.line([(x - 21, y + 6), (x + 20, y + 6)], 2.6, '#e8f8ff')


def field(t, n):
    t.ground('#e2b444', '#91693a')
    slant = -.30 if n % 2 == 0 else .30
    for i in range(-3, 14):
        y = i * 17 + 4
        line = [(x, y + (x - WIDE / 2) * slant) for x in (0, WIDE)]
        t.line([(x, v + 6) for x, v in line], 4.5, '#b98527', .55)
        for x in np.arange(3, WIDE, 7.):
            v = y + (x - WIDE / 2) * slant + t.random.uniform(-1, 1)
            t.line([(x, v + 5), (x + 1, v - 3)], 1.9, '#c7922c')
            t.disc(x + 1.2, v - 5, 2.4, 4.2, '#f6d778')
            t.disc(x + .6, v - 6, 1.1, 2.4, '#fff0b4')


def desert(t, n):
    t.ground('#ecd08c', '#a8834f', .05, 44)
    for k in range(5):
        y = t.high * (.16 + .17 * k)
        wave = [(x, y + math.sin(x / 23 + k * 2 + n) * 5) for x in np.arange(0, WIDE + 4, 4.)]
        t.line([(x, v + 3) for x, v in wave], 3.6, '#cfab63', .55)
        t.line(wave, 2.4, '#fbe9b7', .9)
    spots = t.places(2 if n % 2 == 0 else 3, 46, 36)
    for i, (x, y) in enumerate(spots):
        if i == 2 or (n % 2 and i == 0):
            t.disc(x + 3, y + 1, 12, 4, '#8a6a34', .35, 1)
            t.shape_of([(x - 11, y), (x - 6, y - 10), (x + 4, y - 11), (x + 11, y)], '#b48e58')
            t.shape_of([(x - 11, y), (x - 6, y - 10), (x + 1, y - 11), (x - 1, y)], '#cfac74')
            continue
        y += 12
        t.disc(x + 5, y, 11, 4, '#8a6a34', .4, 1)
        for wide, colour, dx in ((9, '#3c7d46', 0), (3, '#74b765', -2)):
            t.line([(x + dx, y - 2), (x + dx, y - 31)], wide, colour)
            t.line([(x - 12 + dx, y - 21), (x - 12 + dx, y - 14), (x + dx, y - 12)], wide * .72, colour)
            t.line([(x + 11 + dx, y - 26), (x + 11 + dx, y - 18), (x + dx, y - 16)], wide * .72, colour)


def snow(t, n):
    t.ground('#edf4fb', '#8fa3bb', .03, 50, .06)
    for x, y in t.places(4, 44, 22):
        t.disc(x, y, 24, 9, '#cfdff0', .8, 3)
        t.disc(x - 3, y - 3, 18, 6, '#ffffff', .9, 2)
    for x, y in t.places(4 + n, 38, 30):
        fir(t, x, y + 13, 15, ('#2c5f61', '#417f78', '#6aa596', '#6b4a30'), '#ffffff')


def swamp(t, n):
    t.ground('#7f9462', '#5d5038')
    for x, y in t.places(4, 44, 30):
        t.disc(x, y + 1.5, 24, 12, '#55683f', .9)
        t.disc(x, y, 23, 11, '#4f7f7c')
        t.disc(x - 4, y - 2.5, 14, 5, '#74a59d', .8)
    for x, y in t.places(7, 30, 26):
        for dx in (-4, 0, 4):
            t.line([(x + dx, y + 4), (x + dx * 1.5, y - 13)], 1.8, '#48602f')
            t.line([(x + dx * 1.4, y - 13), (x + dx * 1.6, y - 18)], 3.6, '#7a4d2b')


def dirt(t, n):
    t.ground('#b98d5e', '#7b5a3a', .07, 26)
    for x, y in t.places(10, 26, 22):
        k = t.random.uniform(.6, 1.2)
        t.disc(x + 1, y + 1.4, 5 * k, 3 * k, '#8a6440')
        t.disc(x, y, 4.6 * k, 2.8 * k, '#d3ab7c')
    for x, y in t.places(3, 50, 30):
        t.line([(x - 12, y), (x - 4, y + 3), (x + 3, y - 2), (x + 12, y + 2)], 1.6, '#8f6a44')


def lava(t, n):
    t.ground('#4c3f45', '#2c2429', .10, 26)
    pools = t.places(3, 56, 32)
    for x, y in t.places(9, 26, 24):
        if all(math.hypot(x - a, (y - b) * 1.6) > 42 for a, b in pools):
            t.shape_of([(x - 6, y + 2), (x - 3, y - 5), (x + 4, y - 5), (x + 7, y + 2)], '#6e5f66')
    for i, (x, y) in enumerate(pools):
        for k, colour in ((1.25, '#2f2429'), (1., '#e4501e'), (.76, '#ff9a2b'), (.42, '#ffe27a')):
            points = [(x + math.cos(a) * (24 + 5 * math.sin(3 * a + i + n)) * k, y + math.sin(a) * (14 + 3 * math.cos(2 * a + i)) * k)
                      for a in np.linspace(0, 2 * math.pi, 48)[:-1]]
            t.shape_of(points, colour)


def plain(t, n):
    t.ground('#e9e9e9', '#a5a5a5', .02, 50, .05)


def stone(t, n):
    """Paving, for squares inside of a house."""
    t.ground('#aeb4ba', '#6d737a', .03, 30, .06)
    rows, y = 4, 0.
    for i in range(rows + 1):
        high = t.high / rows
        x = -t.random.uniform(0, 30) - (i % 2) * 20
        while x < WIDE:
            wide = t.random.uniform(38, 58)
            tone = t.random.choice(['#bcc2c8', '#a6adb4', '#b3b9bf', '#9fa7af'])
            for d, c in ((1.4, '#868d95'), (3., tone)):
                box = [(x + d) * FINE, (y + d) * FINE, (x + wide - d) * FINE, (y + high - d) * FINE]
                t.layer(lambda pen: pen.rounded_rectangle(box, 5 * FINE, fill=255), c)
            t.line([(x + 7, y + 4.4), (x + wide - 9, y + 4.4)], 1.6, '#d5dade', .8)
            x += wide
        y += high


LANDS = {'grass': (grass, 3), 'forest': (forest, 3), 'hills': (hills, 2), 'mountain': (mountains, 2), 'water': (water, 2),
         'field': (field, 2), 'desert': (desert, 2), 'snow': (snow, 2), 'swamp': (swamp, 1), 'dirt': (dirt, 1),
         'lava': (lava, 1), 'stone': (stone, 1), 'plain': (plain, 1)}


def mark(shape, ring):
    """What lies on a tile that can be chosen: a thick white line, or a soft white face with a line."""
    t = Tile(shape, 0)
    outer, inner = np.asarray(t.mask(6), float), np.asarray(t.mask(15), float)
    alpha = (outer - inner).clip(0) if ring else inner * .42 + (outer - inner).clip(0) * .85
    h, w = alpha.shape
    small = alpha.reshape(h // SMALL, SMALL, w // SMALL, SMALL).mean((1, 3)).round().astype('uint8')
    out = Image.new('RGBA', (small.shape[1], small.shape[0]), (255, 255, 255, 0))
    out.putalpha(Image.fromarray(small))
    return out


def fallen(shape):
    """The shadow of a tile on the table, a little lower than its side."""
    t = Tile(shape, 0)
    body = np.asarray(t.mask(4, SIDE * .9), float)
    soft = Image.fromarray(body.astype('uint8')).filter(ImageFilter.GaussianBlur(5 * FINE))
    h, w = body.shape
    small = np.asarray(soft, float).reshape(h // SMALL, SMALL, w // SMALL, SMALL).mean((1, 3)) * .5
    out = Image.new('RGBA', (small.shape[1], small.shape[0]), (10, 12, 20, 0))
    out.putalpha(Image.fromarray(small.round().astype('uint8')))
    return out


def main(out, only=None):
    for shape in ('hexagon', 'square'):
        tiles = []
        for name, (draw, count) in LANDS.items():
            if only and name not in only:
                continue
            for n in range(count):
                t = Tile(shape, sum(map(ord, name)) * 10 + n)
                draw(t, n)
                tiles.append((name if n == 0 else f'{name}-{n + 1}', t.finish()))
        tiles += [('mark', mark(shape, False)), ('ring', mark(shape, True)), ('shadow', fallen(shape))]
        w, h = tiles[0][1].size
        cols = 6
        rows = (len(tiles) + cols - 1) // cols
        whole = Image.new('RGBA', (cols * (w + GAP) - GAP, rows * (h + GAP) - GAP), (90, 80, 70, 0))
        lines, pivots = [], []
        for i, (name, image) in enumerate(tiles):
            at = (i % cols * (w + GAP), i // cols * (h + GAP))
            whole.paste(image, at)
            lines.append(f'{name} = [{at[0]}, {at[1]}, {w}, {h}]')
        whole.save(f'{out}/{shape}s.webp', quality=86, method=6, alpha_quality=90, exact=True)
        middle = 1 - (h - SIDE * FINE / SMALL) / 2 / h
        with open(f'{out}/{shape}s.toml', 'w') as text:
            text.write(f'# Lands of a board as {shape}s with a side below, {w} pixels wide. Their pivot is the middle of what is on top.\n'
                       '# `mark` and `ring` are white and lie on a tile, for any `tint`. `shadow` lies below it.\n'
                       f'pixels_per_unit = {w}\nfilter = "smooth"\npivot = [0.5, {middle:.4f}]\n\n[frames]\n' + '\n'.join(lines) + '\n')
        print(shape, whole.size, os.path.getsize(f'{out}/{shape}s.webp'))


if __name__ == '__main__':
    main(sys.argv[1], sys.argv[2:])
