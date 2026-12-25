"""Dice that tumble, pieces, chips and the wood of a chess board: `python3 pieces.py PACK ICONS OUT`. PACK is Kenney's
Boardgame Pack and ICONS his Board Game Icons, with the chess men: the forms of the pieces are his. They get a round body here, from the slope of their outline, and are
white, so that a `tint` makes them any colour. Dice, coins, cubes and wood are drawn here from nothing.
"""
import math
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../platformer/art'))
from shapes import picture, read, shifted  # noqa: E402

LINE = np.array([0x35, 0x30, 0x3A], float)
NAMES = ['pawn', 'pawn-small', 'pawn-wide', 'lever', 'man', 'robot', 'meeple', 'house', 'hall', 'chalet', 'tower', 'token',
         'token-flat', 'car', 'boat', 'plane', 'train', 'flag', 'pennant']


def blurred(a, by):
    """The mean of the pixels around, `by` far."""
    return np.asarray(Image.fromarray((a * 255).clip(0, 255).astype('uint8')).filter(ImageFilter.GaussianBlur(by)), float) / 255


def smaller(a, k):
    h, w = a.shape[:2]
    return a.reshape(h // k, k, w // k, k, -1).mean((1, 3))


def body(image, k, round_by=5., line=3.):
    """A flat drawing, `k` times too large, becomes a painted piece: lit from the upper left, with a dark line around."""
    a = np.asarray(image, float)
    seen = a[..., 3] / 255
    tone = a[..., :3].mean(2) / 243
    tone = np.where(tone < .985, .84, 1.)      # What the author has painted darker stays so.
    soft = blurred(seen, round_by * k / 2) * .5 + blurred(seen, round_by * k) * .5
    gy, gx = np.gradient(soft)
    lit = (gx * .6 + gy * .8) * k * round_by * 1.1
    steps = blurred(tone, k * .5)
    ty, tx = np.gradient(steps)
    value = tone * (.93 + np.clip(lit, -.34, .16)) + np.clip((tx * .5 + ty * .8) * k * .4, -.1, .1)
    around = blurred(seen, line * k / 1.6) > .055
    outer = np.where(blurred(around.astype(float), k * .8) > .5, 1., 0.)
    colour = np.where(seen[..., None] > .5, value[..., None] * 255, .30 * 255)
    whole = np.concatenate([np.repeat(colour, 1, 2)] * 3, 2).clip(0, 255) if colour.shape[2] == 1 else colour
    out = smaller(np.concatenate([whole * outer[..., None], outer[..., None] * 255], 2), k)
    share = out[..., 3:] / 255
    rgb = np.where(share > 0, out[..., :3] / np.maximum(share, 1e-6), 76)
    return Image.fromarray(np.concatenate([rgb, share * 255], 2).clip(0, 255).round().astype('uint8'))


def pieces(source):
    """The middle one of the three rows: with two tones, and without a line."""
    shapes = [s for s in read(f'{source}/Vector/piecesWhite.svg') if 70 < np.concatenate(s['parts'])[:, 1].mean() < 128]
    k, out = 4, {}
    for i, name in enumerate(NAMES):
        x = 64 * i + (0 if i else 0)
        mine = [shifted(s, -x, -64) for s in shapes if abs(np.concatenate(s['parts'])[:, 0].mean() - (32 + 64 * i)) < 30]
        image = picture(mine, (-2, -2, 68, 68), 1.75 * k, 1, (243, 243, 243))
        out[name] = body(image, k)
    return out


def chess_men(source):
    k, out = 4, {}
    for name in ('king', 'queen', 'rook', 'bishop', 'knight', 'pawn'):
        image = Image.open(f'{source}/PNG/Double (128px)/chess_{name}.png').convert('RGBA').getchannel('A')
        image = image.resize((108 * k, 108 * k), Image.LANCZOS).point(lambda v: 255 if v > 127 else 0)
        whole = Image.new('L', (120 * k, 120 * k), 0)
        whole.paste(image, (6 * k, 6 * k))
        white = Image.new('RGBA', whole.size, (243, 243, 243, 0))
        white.putalpha(whole)
        out[f'chess-{name}'] = body(white, k, 6.)
    return out


def disc_side(wide, high, thick, face, notches=None, k=4):
    """A round thing that lies, seen from the front."""
    w, h = (wide + 8) * k, (high + thick + 8) * k
    y, x = np.mgrid[0:h, 0:w] / k - 4
    cx, cy = wide / 2, high / 2
    r = np.hypot((x - cx) / (wide / 2), (y - cy) / (high / 2))
    top = r <= 1
    low = np.hypot((x - cx) / (wide / 2), (y - cy - thick) / (high / 2)) <= 1
    side = (low | ((np.abs(x - cx) <= wide / 2) & (y > cy) & (y < cy + thick))) & ~top
    value = np.zeros((h, w))
    around = (x - cx) / (wide / 2)
    value[side] = (.62 + .22 * (1 - np.abs(around + .35)))[side]
    if notches:
        a = np.arccos(np.clip(around, -1, 1))
        value = np.where(side & (np.floor(a / math.pi * notches + .25) % 2 == 0), value * .72, value)
    a = np.arctan2((y - cy) / high, (x - cx) / wide)
    value = np.where(top, face(r, a), value)
    seen = (top | side).astype(float)
    outer = blurred(seen, 1.8 * k) > .055
    whole = np.stack([np.where(seen > 0, value, .28) * 255] * 3 + [np.full((h, w), 255.)], 2) * outer[..., None]
    out = smaller(whole, k)
    share = out[..., 3:] / 255
    return Image.fromarray(np.concatenate([np.where(share > 0, out[..., :3] / np.maximum(share, 1e-6), 70), share * 255], 2)
                           .clip(0, 255).round().astype('uint8'))


def chip(flat):
    """A chip for playing: six dark marks on its rim, so that one tint gives both tones."""
    def face(r, a):
        marks = (np.floor((a / math.pi + 1) * 6 + .5) % 2 == 0)
        value = np.where(r > .74, np.where(marks, 1., .42), .92)
        value = np.where((r > .70) & (r <= .75), .70, value)
        value = np.where((r > .46) & (r < .50), .76, value)
        return value * (1.02 - .10 * (np.sin(a) * r))
    return disc_side(88, 88, 5, face) if flat else disc_side(88, 52, 13, face, 9)


def paint(image, dark, light):
    """From grey to colours: a gold coin."""
    a = np.asarray(image, float)
    k = (a[..., :1] / 255) ** 1.15
    rgb = np.array(dark, float) * (1 - k) + np.array(light, float) * k
    return Image.fromarray(np.concatenate([rgb, a[..., 3:]], 2).clip(0, 255).round().astype('uint8'))


def coin(turn, k=4):
    """A gold coin that turns, `turn` from 0 to 1 for half a turn."""
    size, thick = 72, 9
    c, s = math.cos(math.pi * turn), math.sin(math.pi * turn)
    w = h = (size + 12) * k
    y, x = np.mgrid[0:h, 0:w] / k - 6 - size / 2
    half = size / 2
    wide = max(abs(c) * half, .5)
    off = s * thick / 2
    near = np.hypot((x + off) / wide, y / half) <= 1
    far = np.hypot((x - off) / wide, y / half) <= 1
    rim = (near | far | ((np.abs(y) < half) & (np.abs(x) <= off))) & ~near
    u, v = (x + off) / wide, y / half
    r = np.hypot(u, v)
    a = np.arctan2(v, u)
    star = r * (1 + .55 * np.cos(5 * (a + math.pi / 2)) * -1) < .40
    face = np.where(r > .80, .97, .78)
    face = np.where((r > .77) & (r < .82), .55, face)
    face = np.where(star, .99, face)
    face = face + .12 * np.clip(-(u + v) * .8, -1, 1) + .25 * np.exp(-((u + v * .6 - 1.3 + 2.6 * turn) ** 2) / .03)
    value = np.where(near, face * (.80 + .2 * abs(c)), 0)
    value = np.where(rim, .50 + .16 * (np.sin(v * 46) > 0), value)
    seen = (near | rim).astype(float)
    outer = blurred(seen, 1.7 * k) > .055
    whole = np.stack([np.where(seen > 0, value, 0) * 255] * 3 + [np.full((h, w), 255.)], 2) * outer[..., None]
    out = smaller(whole, k)
    share = out[..., 3:] / 255
    grey = np.where(share > 0, out[..., :3] / np.maximum(share, 1e-6), 0)
    return paint(Image.fromarray(np.concatenate([grey, share * 255], 2).clip(0, 255).round().astype('uint8')), (96, 48, 14), (255, 224, 104))


def solid(points, faces, k=4, size=(84, 84)):
    """A thing with flat sides: each face has its corners and its brightness."""
    image = Image.new('L', (size[0] * k, size[1] * k), 0)
    seen = Image.new('L', image.size, 0)
    for corners, value in faces:
        at = [(points[i][0] * k, points[i][1] * k) for i in corners]
        ImageDraw.Draw(image).polygon(at, fill=round(value * 255))
        ImageDraw.Draw(seen).polygon(at, fill=255)
    a, s = np.asarray(image, float), np.asarray(seen, float) / 255
    # Edges are worn: a little light along each.
    edge = np.abs(np.asarray(image.filter(ImageFilter.GaussianBlur(k * .7)), float) - a) * s
    a = a + edge * .5
    outer = blurred(s, 1.7 * k) > .055
    whole = np.stack([np.where(s > 0, a, 72)] * 3 + [np.full(s.shape, 255.)], 2) * outer[..., None]
    out = smaller(whole, k)
    share = out[..., 3:] / 255
    return Image.fromarray(np.concatenate([np.where(share > 0, out[..., :3] / np.maximum(share, 1e-6), 70), share * 255], 2)
                           .clip(0, 255).round().astype('uint8'))


def things():
    cube = solid([(42, 14), (72, 28), (72, 60), (42, 76), (12, 60), (12, 28), (42, 43)],
                 [((0, 1, 6, 5), 1.), ((5, 6, 3, 4), .84), ((6, 1, 2, 3), .64)])
    gem = solid([(26, 16), (58, 16), (76, 38), (42, 76), (8, 38), (32, 38), (54, 38)],
                [((0, 1, 6, 5), 1.), ((0, 5, 4), .82), ((1, 2, 6), .74), ((4, 5, 3), .66), ((5, 6, 3), .88), ((6, 2, 3), .5)])
    bar = solid([(26, 30), (66, 30), (78, 58), (14, 58), (22, 36), (58, 36), (68, 66), (4, 66), (70, 30)],
                [((4, 5, 6, 7), .86), ((4, 0, 8, 5), 1.), ((5, 8, 2, 6), .62)])
    return {'cube': cube, 'gem': gem, 'bar': bar}


# --- Dice -------------------------------------------------------------------------------------------------------------

EDGE = 76           # Pixels from side to side.
ROUND = .17         # How round its edges are, of half a side.
FRAMES = 20
DIE = 132           # Pixels of a frame.
PIPS = {1: [(0, 0)], 2: [(-1, -1), (1, 1)], 3: [(-1, -1), (0, 0), (1, 1)], 4: [(-1, -1), (1, -1), (-1, 1), (1, 1)],
        5: [(-1, -1), (1, -1), (0, 0), (-1, 1), (1, 1)], 6: [(-1, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (1, 1)]}


def about(axis, angle):
    c, s = math.cos(angle), math.sin(angle)
    return np.array({'x': [[1, 0, 0], [0, c, -s], [0, s, c]], 'y': [[c, 0, s], [0, 1, 0], [-s, 0, c]],
                     'z': [[c, -s, 0], [s, c, 0], [0, 0, 1]]}[axis])


def tumble(i):
    """How the die lies in frame `i`: it rolls to the right, less and less, and comes to rest with one side up."""
    left = 1 - i / (FRAMES - 1)
    roll = -2 * math.pi * 1.25 * left ** 1.6
    wobble = math.sin(left * math.pi * 2.3) * .55 * left ** .6
    return about('x', wobble) @ about('y', roll) @ about('z', -.9 * left ** 1.2)


def die_frame(turn, k=3):
    """What is seen from above: how bright each point is, and where on the die it is."""
    n = DIE * k
    y, x = np.mgrid[0:n, 0:n]
    unit = EDGE * k / 2
    x, y = (x + .5 - n / 2) / unit, -(y + .5 - n / 2) / unit
    at = np.stack([x, y, np.full(x.shape, 2.2)], 2)
    ray = np.array([0, 0, -1.])
    inner = 1 - ROUND

    def far(p):
        q = np.abs(p @ turn) - inner       # Back into the die's own space.
        return np.linalg.norm(np.maximum(q, 0), axis=2) + np.minimum(q.max(2), 0) - ROUND
    for _ in range(40):
        at = at + ray * far(at)[..., None]
    hit = far(at) < .02
    e = .004
    normal = np.stack([far(at + d) - far(at - d) for d in np.eye(3) * e], 2) / (2 * e)
    normal /= np.maximum(np.linalg.norm(normal, axis=2, keepdims=True), 1e-6)
    return hit, normal, at @ turn


def dice():
    """The body, white for any tint, and the pips for each side that can come up, as pictures of their own."""
    k = 3
    bodies, marks = [], {n: [] for n in PIPS}
    # Which number is on which side when `n` is above, seen in the die's own space: +z, -z, +x, -x, +y, -y.
    for i in range(FRAMES):
        hit, normal, own = die_frame(tumble(i), k)
        up = normal[..., 2].clip(0, 1)
        value = .50 + .50 * up ** 1.4 + .05 * normal[..., 1] - .04 * normal[..., 0]
        # Each face a little different, so that it is seen to turn.
        side = np.abs(own).argmax(2)
        value = value - .045 * (side == 0) - .02 * (side == 1)
        seen = hit.astype(float)
        outer = blurred(seen, 1.7 * k) > .055
        whole = np.stack([np.where(hit, value.clip(0, 1) * 255, 74)] * 3 + [np.full(hit.shape, 255.)], 2) * outer[..., None]
        out = smaller(whole, k)
        share = out[..., 3:] / 255
        bodies.append(Image.fromarray(np.concatenate([np.where(share > 0, out[..., :3] / np.maximum(share, 1e-6), 74),
                                                      share * 255], 2).clip(0, 255).round().astype('uint8')))
        for n in PIPS:
            rest = [m for m in PIPS if m not in (n, 7 - n)]
            faces = [(2, 1, n), (2, -1, 7 - n), (0, 1, rest[0]), (0, -1, 7 - rest[0]),
                     (1, 1, next(m for m in rest if m not in (rest[0], 7 - rest[0])))]
            faces.append((1, -1, 7 - faces[-1][2]))
            dark = np.zeros(hit.shape)
            for axis, sign, number in faces:
                a, b = [c for c in range(3) if c != axis]
                on = hit & (own[..., axis] * sign > .985)
                for px, py in PIPS[number]:
                    dark = np.maximum(dark, on & (np.hypot(own[..., a] - px * .47, own[..., b] - py * .47) < (.27 if number == 1 else .18)))
            alpha = smaller(dark, k)[..., 0]
            marks[n].append((alpha * 15).round() * 17)
    return bodies, marks


# --- Wood -------------------------------------------------------------------------------------------------------------

def grain(size, seed, light, dark, slope=0.):
    """Wood whose grain runs from left to right."""
    rng = np.random.RandomState(seed)
    h, w = size

    def noise(cw, ch):
        grid = Image.fromarray((rng.rand(int(h / ch) + 3, int(w / cw) + 3) * 255).astype('uint8'))
        big = grid.resize((round(grid.width * cw), round(grid.height * ch)), Image.BICUBIC)
        return np.asarray(big, float)[:h, :w] / 255 - .5
    y = np.mgrid[0:h, 0:w][0]
    bend = noise(300, 70) * 46
    rings = np.sin((y + bend + slope) / 5.2) * .5 + np.sin((y + bend * 1.4) / 2.1) * .22
    fibre = noise(60, 1.4) * .9 + noise(24, 1.1) * .5
    k = (.5 + .23 * rings + .42 * fibre + .5 * noise(260, 120)).clip(0, 1)[..., None]
    return np.array(dark, float) * k + np.array(light, float) * (1 - k)


CELL = 128


def chess():
    """Squares that lie beside each other without a gap, three of each wood, and a frame of half a cell around them."""
    out = {}
    kinds = {'light': ((241, 211, 160), (219, 178, 120)), 'dark': ((150, 98, 62), (110, 66, 42)),
             'pale': ((240, 238, 232), (214, 212, 208)), 'green': ((104, 146, 98), (78, 118, 78))}
    y, x = np.mgrid[0:CELL, 0:CELL]
    near = np.minimum(np.minimum(x, y), np.minimum(CELL - 1 - x, CELL - 1 - y))
    for i, (name, (light, dark)) in enumerate(kinds.items()):
        for n in range(3):
            a = grain((CELL, CELL), 40 * i + n, light, dark, n * 40)
            if name in ('pale', 'green'):       # Painted, so that the grain hardly shows.
                a = a * .35 + (np.array(light, float) + np.array(dark, float)) / 2 * .65 + 6
            a = a * (1.02 - .05 * (x + y) / CELL / 2)[..., None]
            a = np.where((near < 1)[..., None], a * .80, a)
            lit = ((x == 1) | (y == 1)) & (near >= 1)
            a = np.where(lit[..., None], a * 1.07, a)
            out[name if n == 0 else f'{name}-{n + 1}'] = a
    rng = np.random.RandomState(5)      # Felt goes on at its sides without a seam.
    cloth = np.zeros((CELL, CELL))
    for by, much in ((1, 9.), (2, 7.), (5, 3.)):
        dots = rng.randn(CELL, CELL)
        near_dots = sum(np.roll(np.roll(dots, a, 0), b, 1) for a in range(-by, by + 1) for b in range(-by, by + 1)) / (2 * by + 1)
        cloth += near_dots * much
    out['felt'] = np.repeat((226 + cloth)[..., None], 3, 2)
    frame = grain((CELL, CELL * 2), 7, (118, 72, 46), (76, 42, 28))
    out = {name: np.concatenate([a, np.full((CELL, CELL, 1), 255.)], 2) for name, a in out.items()}
    # The frame: `edge` lies above the board, and the others are it, turned. Its shadow falls outside.
    thick = 58

    def rail(a, depth):
        """`depth` is how far from the board, in pixels."""
        shade = np.interp(depth, [0, 3, 5, 12, thick - 9, thick - 3, thick], [.42, .55, 1.12, 1.03, .98, .80, .55])
        gold = (depth > 13) & (depth < 17)
        c = a * shade[..., None]
        return np.where(gold[..., None], np.array([222., 176, 96]) * (.95 - .1 * (depth > 15))[..., None], c)
    depth = CELL - 1. - y
    wood = frame[:, :CELL]
    fade = lambda d: np.interp(d, [thick - 1, thick, thick + 26], [255, 120, 0])
    top = np.concatenate([rail(wood, depth), fade(depth)[..., None]], 2)
    corner_depth = np.maximum(CELL - 1. - y, CELL - 1. - x)
    outer = np.hypot((CELL - 1. - y - (thick - 14)).clip(0), (CELL - 1. - x - (thick - 14)).clip(0)) + thick - 14
    corner_depth = np.where(corner_depth > thick - 14, outer, corner_depth)
    upper = (CELL - 1. - y) > (CELL - 1. - x)
    mitre = np.where(upper[..., None], wood, wood.transpose(1, 0, 2))
    corner = np.concatenate([rail(mitre, corner_depth), fade(corner_depth)[..., None]], 2)
    black = lambda a: np.where((a[..., 3:] < 254), np.concatenate([a[..., :3] * 0 + 12, a[..., 3:]], 2), a)
    top, corner = black(top), black(corner)
    out['edge-top'] = top
    out['edge-left'] = top.transpose(1, 0, 2)
    out['edge-bottom'] = top[::-1]
    out['edge-right'] = top.transpose(1, 0, 2)[:, ::-1]
    out['corner-top-left'] = corner
    out['corner-top-right'] = corner[:, ::-1]
    out['corner-bottom-left'] = corner[::-1]
    out['corner-bottom-right'] = corner[::-1, ::-1]
    return {name: Image.fromarray(a.clip(0, 255).round().astype('uint8')) for name, a in out.items()}


# --- Files ------------------------------------------------------------------------------------------------------------

def pack(file, head, images, wide=1024, gap=2, quality=88, tail='', pivots=None, trim=True, alpha_only=False):
    """`images` by name, each with the pixel of it that is at the entity. What is empty around them is left out."""
    cut = {}
    for name, (image, at) in images.items():
        box = (image.getchannel('A') if image.mode == 'RGBA' else image).point(lambda v: 255 if v > 3 else 0).getbbox() if trim else None
        box = box or (0, 0) + image.size
        cut[name] = (image.crop(box), (at[0] - box[0], at[1] - box[1]))
    order = sorted(cut, key=lambda n: (-cut[n][0].height, list(cut).index(n)))
    x = y = high = used = 0
    spot, seen = {}, {}
    for name in order:
        image = cut[name][0]
        key = (image.size, image.tobytes())
        if key in seen:
            spot[name] = seen[key]
            continue
        if x + image.width > wide:
            x, y, high = 0, y + high + gap, 0
        spot[name] = seen[key] = (x, y)
        x, high = x + image.width + gap, max(high, image.height)
        used = max(used, x - gap)
    size = (used, y + high)
    if alpha_only:
        alpha = Image.new('L', size, 0)
        for name, at in spot.items():
            alpha.paste(cut[name][0], at)
        whole = Image.new('RGBA', size, (255, 255, 255, 0))
        whole.putalpha(alpha)
        whole.save(file + '.webp', lossless=True, quality=100, method=6, exact=True)
    else:
        whole = Image.new('RGBA', size, (74, 70, 78, 0))
        for name, at in spot.items():
            whole.paste(cut[name][0], at)
        whole.save(file + '.webp', quality=quality, method=6, alpha_quality=90, exact=True)
    with open(file + '.toml', 'w') as text:
        text.write(head + '\n[frames]\n')
        for name, (image, _) in cut.items():
            text.write(f'{name} = [{spot[name][0]}, {spot[name][1]}, {image.width}, {image.height}]\n')
        text.write('\n[pivots]\n')
        for name, (image, at) in cut.items():
            px, py = at[0] / image.width, 1 - at[1] / image.height
            if abs(px - .5) > .004 or abs(py - .5) > .004:
                text.write(f'{name} = [{px:.4f}, {py:.4f}]\n')
        text.write(tail)
    print(os.path.basename(file), size, os.path.getsize(file + '.webp'), len(seen))


def listed(name, count):
    return '"' + ', '.join(f'{name}-{i:02}' for i in range(count)) + '"'


def main(source, icons, out):
    images = {}
    for name, image in pieces(source).items():
        images[name] = (image, (image.width / 2, image.height * (.5 if name.startswith('token') else .86)))
    for name, image in chess_men(icons).items():
        images[name] = (image, (image.width / 2, image.height * .88))
    for name, image in {'chip': chip(True), 'chip-lying': chip(False), **things()}.items():
        images[name] = (image, (image.width / 2, image.height / 2))
    for i in range(12):
        image = coin(i / 12)
        images[f'coin-{i:02}'] = (image, (image.width / 2, image.height / 2))
    y, x = np.mgrid[0:64, 0:112]
    soft = (1 - np.hypot((x + .5 - 56) / 54, (y + .5 - 32) / 30)).clip(0, 1) ** .8
    blob = np.concatenate([np.zeros((64, 112, 3)) + 12, (soft * 200)[..., None]], 2).astype('uint8')
    images['shadow'] = (Image.fromarray(blob), (56, 32))
    pack(f'{out}/pieces', '# Pieces, chips, cubes and gems. All but the gold coin are white, for any `tint`. The pivot of those that stand is\n'
         '# their foot. `shadow` lies below them.\npixels_per_unit = 128\nfilter = "smooth"\n'
         f'clips.coin = {{ frames = {listed("coin", 12)}, fps = 14 }}\n', images)

    bodies, marks = dice()
    middle = (DIE / 2, DIE / 2)
    pack(f'{out}/die', '# A die that rolls to the right and comes to rest, without its pips, which are in `pips`. White, for any `tint`.\n'
         'pixels_per_unit = 128\nfilter = "smooth"\n'
         f'clips.roll = {{ frames = {listed("roll", FRAMES)}, fps = 24, mode = "once" }}\n',
         {f'roll-{i:02}': (image, middle) for i, image in enumerate(bodies)})
    clips = ''.join(f'clips.roll-{n} = {{ frames = {listed(n, FRAMES)}, fps = 24, mode = "once" }}\n' for n in PIPS)
    pack(f'{out}/pips', '# The pips of a die that rolls. `1-19` to `6-19` are those of a die that lies. White, for any `tint`.\n'
         'pixels_per_unit = 128\nfilter = "smooth"\n' + clips,
         {f'{n}-{i:02}': (Image.fromarray(a.astype('uint8')), middle) for n in PIPS for i, a in enumerate(marks[n])}, alpha_only=True)

    tiles = chess()
    cols = 5
    whole = Image.new('RGBA', (cols * (CELL + 4), (len(tiles) + cols - 1) // cols * (CELL + 4)), (0, 0, 0, 0))
    with open(f'{out}/chess.toml', 'w') as text:
        frames = []
        for i, (name, image) in enumerate(tiles.items()):
            at = (i % cols * (CELL + 4) + 2, i // cols * (CELL + 4) + 2)
            for dx, dy in ((-2, 0), (2, 0), (0, -2), (0, 2), (0, 0)):       # The edge goes on, so that no gap can show.
                whole.paste(image, (at[0] + dx, at[1] + dy))
            frames.append(f'{name} = [{at[0]}, {at[1]}, {CELL}, {CELL}]')
        text.write('# Squares of wood that lie beside each other without a gap, and a frame of half a cell around them, for a tile map.\n'
                   '# `felt` is grey, for any `tint` of the layer: a table cloth.\n'
                   f'pixels_per_unit = {CELL}\nfilter = "smooth"\n')
        for name in ('light', 'dark', 'pale', 'green'):
            text.write(f'terrains.{name} = {{ kind = "one", tiles = ["{name}"], vary = {{ {name} = ["{name}", "{name}-2", "{name}-3"] }} }}\n')
        text.write('terrains.felt = { kind = "one", tiles = ["felt"] }\n')
        for name in tiles:
            if '-' in name and not name[-1].isdigit():
                text.write(f'terrains.{name} = {{ kind = "one", tiles = ["{name}"] }}\n')
        text.write('\n[frames]\n' + '\n'.join(frames) + '\n')
    whole.save(f'{out}/chess.webp', quality=86, method=6, alpha_quality=90, exact=True)
    print('chess', whole.size, os.path.getsize(f'{out}/chess.webp'))


if __name__ == '__main__':
    main(*sys.argv[1:4])
