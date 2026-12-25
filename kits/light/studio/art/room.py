"""room.py studio|base|dungeon OUT.jpg: what metal mirrors in a room that is not there. Made from nothing.
`studio` has lamps with cloth in front of them, high enough to stay out of most pictures, above a plain grey.
`base` has the lamps of a ceiling, and at the height of the eye the black of space with stars, for windows.
`dungeon` has the glow of torches on dark walls, and some cold light from above."""
import sys
import numpy as np
np.seterr(all='ignore')
from PIL import Image

H = 1024 if sys.argv[1] != 'base' else 2048          # Twice as large as the picture.
up = np.radians(90 - (np.arange(H) + .5) / H * 180)[:, None]; around = np.radians((np.arange(2 * H) + .5) / H * 180 - 180)[None]
D = np.dstack([np.cos(up) * np.sin(around), np.repeat(np.sin(up), 2 * H, 1), -np.cos(up) * np.cos(around)])   # x east, y up, z south
step = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))

def lamp(high, east, wide, tall, soft=.10):
    """A rectangle that looks to the middle, its place and its size in degrees."""
    a, b = np.radians(high), np.radians(east); n = np.array([np.cos(a) * np.sin(b), np.sin(a), -np.cos(a) * np.cos(b)])
    r = np.array([np.cos(b), 0, np.sin(b)]); t = np.cross(r, n); f = D @ n; x, y = (D @ r) / f, (D @ t) / f
    w, h = np.tan(np.radians(wide / 2)), np.tan(np.radians(tall / 2)); d = np.minimum(w - np.abs(x), h - np.abs(y))
    fall = 1 - .35 * ((x / w) ** 2 + (y / h) ** 2) / 2                # Brighter in the middle, as cloth is.
    return np.where(f > 0, step(0, soft, d) * fall, 0)[..., None]

def studio():
    high = np.degrees(up)[..., None]; c = lambda *v: np.array(v)
    wall = c(.40, .413, .430) * (1 - .86 * step(2, 50, high)) * (1 - .30 * step(0, -80, high)); wall = np.repeat(wall, 2 * H, 1)
    for l, k in ((lamp(48, 228, 62, 40), c(1.0, .97, .92) * 1.25), (lamp(42, 118, 34, 44), c(.80, .90, 1.0) * .62), (lamp(50, 20, 80, 10, .05), c(.95, .97, 1.0) * 1.0)):
        wall = wall * (1 - l) + k * l
    return wall

def base():
    rng = np.random.default_rng(4); high = np.degrees(up)[..., None]
    c = np.array([.006, .010, .022]) * (1 + 2.2 * np.exp(-(high / 12) ** 2)); c = np.repeat(c, 2 * H, 1)
    for _ in range(1700):                                             # Stars, evenly over the ball.
        y, x = int((np.arccos(rng.uniform(-.1, .6)) / np.pi) * H), rng.integers(2 * H); s = rng.random() ** 5
        c[y:y + 2 + (s > .5), x:x + 2 + (s > .5)] += (.12 + 1.3 * s) * np.array([rng.uniform(.8, 1), .95, rng.uniform(.9, 1.1)])
    dist = 3 / np.maximum(D[..., 1], 1e-3); x, z = D[..., 0] * dist, D[..., 2] * dist              # The ceiling, three metres higher.
    near = lambda v, every, half, soft: 1 - step(half, half + soft, np.abs((v + every / 2) % every - every / 2))
    on = (near(x + 1.6, 3.2, .42, .10) * near(z, 2.4, .85, .10) * (1 - step(4.2, 6.5, np.hypot(x, z))) * (D[..., 1] > 0))[..., None]
    roof = ((1 - step(4.2, 6.5, np.hypot(x, z))) * (D[..., 1] > 0))[..., None]
    c = c * (1 - roof) + np.array([.085, .105, .130]) * roof
    floor = step(0, -.35, D[..., 1])[..., None]; c = c * (1 - floor) + np.array([.170, .190, .215]) * floor
    return c * (1 - on) + np.array([.92, .98, 1.06]) * on

def dungeon():
    high = np.degrees(up)[..., None]; east = np.degrees(around)[..., None]
    c = np.array([.0040, .0055, .0095]) * (1 + 3 * step(0, -60, high)); c = np.repeat(c, 2 * H, 1)
    for k, (at, h, s) in enumerate(((-150, 24, 1.), (-78, 30, .7), (-20, 27, .9), (52, 23, .8), (118, 29, 1.))):
        d = np.hypot(((east - at + 180) % 360 - 180) * np.cos(np.radians(h)), (high - h) * .8)
        c = c + np.array([1.0, .50, .17]) * s * (.85 * np.exp(-(d / 5) ** 2) + .07 * np.exp(-(d / 15) ** 2))
    return c + np.array([.42, .55, .80]) * step(62, 80, high)

c = dict(studio=studio, base=base, dungeon=dungeon)[sys.argv[1]](); c = c.reshape(H // 2, 2, H, 2, 3).mean((1, 3)); c = np.clip(c, 0, 1)
c = np.where(c <= .0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - .055) + np.random.default_rng(1).uniform(-.5, .5, c.shape) / 255
Image.fromarray(np.uint8(np.round(np.clip(c, 0, 1) * 255))).save(sys.argv[2], quality=92, subsampling=0, optimize=True)
