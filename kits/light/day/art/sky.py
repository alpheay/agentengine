"""sky.py: panoramas of high range (.hdr) as pictures for the sky of a game: brightness, colour and size.
python sky.py NAME PANORAMA.hdr OUT.jpg     The numbers for each name are in LOOKS."""
import sys, re, os
import numpy as np
np.seterr(all='ignore')
from PIL import Image

# want: the brightness in the middle of the upper half. blue, warm: how much stronger these colours get. hue: blue turns
# towards green below 0 and towards violet above. tint: the colour of all light. rim: one more, for the haze up to so many
# degrees above the horizon. mist: a colour and how many degrees high. What is darker there gets lighter, because the
# engine lets the ground vanish in the colour of the horizon, and that must not be darker than the ground on the side
# away from the sun. stars: how much brighter they get. turn: the picture to the right, in degrees, so that the sun
# stands where a light prefab wants it.
LOOKS = {
    'noon': dict(want=.29, blue=1.5, warm=1.1, hue=-8, rim=(1, 1, 1.03, 14), mist=('b8d2ea', 7), turn=199),
    'day': dict(want=.36, blue=1.5, warm=1.1, hue=-14, rim=(.93, 1.02, 1.08, 16), mist=('b4cbe3', 6.5), turn=206),
    'golden': dict(want=.30, blue=1.15, warm=1.45, hue=4, tint=(1.10, .98, .90), rim=(1.28, .90, .70, 24), mist=('dcaa8c', 7), turn=212),
    'sunset': dict(want=.23, blue=1.35, warm=1.35, hue=0, tint=(1.0, .97, 1.04), rim=(1.38, .92, .74, 14), mist=('c08a93', 11), turn=256),
    'overcast': dict(want=.44, blue=1.35, warm=.8, hue=-4, tint=(.96, 1, 1.05), mist=('aab6c6', 9), turn=190),
    'night': dict(want=.034, blue=1.7, warm=.6, hue=-4, tint=(.8, .97, 1.2), stars=5, mist=('2f4f74', 9), turn=192),
}

def read(path):
    b = open(path, 'rb').read(); i = b.index(b'\n\n') + 2; j = b.index(b'\n', i)
    m = re.match(rb'-Y (\d+) \+X (\d+)', b[i:j]); h, w = int(m[1]), int(m[2]); d = np.frombuffer(b, np.uint8, offset=j + 1)
    o = np.zeros((h, 4, w), np.uint8); k = 0
    for y in range(h):
        assert d[k] == 2 and d[k + 1] == 2; k += 4
        for c in range(4):
            x = 0; row = o[y, c]
            while x < w:
                n = int(d[k]); k += 1
                if n > 128: row[x:x + n - 128] = d[k]; k += 1; x += n - 128
                else: row[x:x + n] = d[k:k + n]; k += n; x += n
    e = o[:, 3].astype(int)
    return (o[:, :3].transpose(0, 2, 1).astype(np.float32)) * np.where(e > 0, 2.0 ** (e - 136), 0)[..., None].astype(np.float32)

A = np.array([[.4122214708, .5363325363, .0514459929], [.2119034982, .6806995451, .1073969566], [.0883024619, .2817188376, .6299787005]])
B = np.array([[.2104542553, .7936177850, -.0040720468], [1.9779984951, -2.4285922050, .4505937099], [.0259040371, .7827717662, -.8086757660]])
def lab(c): return np.cbrt(np.maximum(c, 0) @ A.T) @ B.T
def rgb(l): return ((l @ np.linalg.inv(B).T) ** 3) @ np.linalg.inv(A).T
def srgb(v): v = np.clip(v, 0, 1); return np.where(v <= .0031308, v * 12.92, 1.055 * v ** (1 / 2.4) - .055)

def curve(c):
    """Straight up to 0.55, then slower towards 1, by the brightest channel, so that colours keep their hue."""
    m = c.max(-1, keepdims=True); o = np.clip(m - .55, 0, None); n = np.minimum(m, .55) + o / (1 + o / .45)
    k = c * n / np.maximum(m, 1e-9); white = np.clip((m - 1.5) / 12, 0, 1) ** .5
    return k + (n - k) * white

def grade(a, want, blue=1, warm=1, hue=0, tint=(1, 1, 1), rim=None, mist=None, stars=0, turn=0):
    a = np.roll(a, round(turn / 360 * a.shape[1]), 1)
    if stars:                                       # What is much brighter than all around it.
        y = a.max(-1); around = np.maximum.reduce([np.roll(y, m, k) for k in (0, 1) for m in (-4, 4)])
        point = np.clip(y / np.maximum(around, 1e-6) - 1.6, 0, 1)[..., None]; point[len(a) // 2:] = 0; a = a * (1 + stars * point)
    if rim is not None:                             # The colour of the haze at the horizon, so many degrees high.
        up = np.abs(np.linspace(90, -90, len(a)))[:, None, None]; a = a * (1 + (np.array(rim[:3]) - 1) * np.exp(-(up / rim[3]) ** 2))
    y = a @ np.array([.2126, .7152, .0722]); a = curve(a * (want / float(np.median(y[:len(y) // 2]))) * np.array(tint))
    l = lab(a); cool = np.clip(-np.cos(np.arctan2(l[..., 2], l[..., 1]) - np.radians(75)), 0, 1) ** .5
    k = warm + (blue - warm) * cool; t = np.radians(hue) * cool; u, v = l[..., 1] * k, l[..., 2] * k
    l[..., 1], l[..., 2] = u * np.cos(t) - v * np.sin(t), u * np.sin(t) + v * np.cos(t)
    c = np.clip(rgb(l), 0, 1)
    if mist is not None:
        m = np.array([int(mist[0][i:i + 2], 16) / 255 for i in (0, 2, 4)]); m = np.where(m <= .04045, m / 12.92, ((m + .055) / 1.055) ** 2.4)
        up = np.abs(np.linspace(90, -90, len(c)))[:, None, None]; c = c + np.maximum(m - c, 0) * np.exp(-(up / mist[1]) ** 4)
    return srgb(c)

if __name__ == '__main__':
    name, source, out = sys.argv[1:4]; width = int(sys.argv[4]) if len(sys.argv) > 4 else 2048
    if source.endswith('.npy'): a = np.load(source)
    else:
        a = read(source); h, w, _ = a.shape; k = w // width; a = a.reshape(h // k, k, width, k, 3).mean((1, 3))
        if os.environ.get('KEEP'): np.save(os.environ['KEEP'], a)
    Image.fromarray(np.uint8(np.round(grade(a, **LOOKS[name]) * 255))).save(out, quality=90, subsampling=0, optimize=True)
    print(name, os.path.getsize(out) // 1024, 'KB')
