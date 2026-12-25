"""paint.py FOLDER OUT [NAME..]: photographed surfaces become painted ones, so that they fit plain figures.
Strokes instead of grains (the filter of Kuwahara with eight parts), clear colours, and bumps without the finest ones.
FOLDER/<name>/ holds color.webp and normal.jpg with 1024 texels, as the authors made them. OUT/<name>/ gets 512."""
import sys, os
import numpy as np
np.seterr(all='ignore')
from PIL import Image

# to: the colour that it has on the whole. colorful: how far the others are from that. stroke: how wide the brush is, in
# texels. flat: how much of the light and dark places is taken away, which one would see again and again. bumps, soft: how
# strong they are, and how wide the finest one is.
LOOKS = {
    'grass': dict(to='#6d9640', colorful=1.2, stroke=9, bumps=.8),
    'lawn': dict(to='#79a648', colorful=1.2, stroke=8, bumps=.7),
    'meadow': dict(to='#8c9450', colorful=1.5, stroke=9),
    'forest-floor': dict(to='#7a5a38', colorful=1.2, stroke=9),
    'dirt': dict(to='#8f6b49', colorful=1.2, stroke=10),
    'mud': dict(to='#5d4836', colorful=1.2, stroke=11),
    'sand': dict(to='#dbbb80', colorful=1.2, stroke=9, bumps=.8),
    'snow': dict(to='#e3ebf5', colorful=1, stroke=9, bumps=.8),
    'gravel': dict(to='#a49d92', colorful=1.4, stroke=6),
    'bark': dict(to='#7d5a40', colorful=1.2, stroke=9),
    'rock': dict(to='#7d818b', colorful=1, stroke=11),
    'cliff': dict(to='#8f8a84', colorful=1.2, stroke=10),
    'cobblestone': dict(to='#99958f', colorful=1.7, stroke=9),
    'castle': dict(to='#a0978a', colorful=1.1, stroke=12),
    'stone-wall': dict(to='#8c929b', colorful=1.3, stroke=11),
    'brick': dict(to='#a3604c', colorful=1.2, stroke=8),
    'brick-old': dict(to='#b4785a', colorful=1.2, stroke=8),
    'plaster': dict(to='#ddd6c9', colorful=1.2, stroke=11, bumps=.9),
    'concrete': dict(to='#a7a5a1', colorful=1, stroke=9),
    'asphalt': dict(to='#5b5e65', colorful=1, stroke=5),
    'planks': dict(to='#94704f', colorful=1.6, stroke=8),
    'roof-clay': dict(to='#b85f40', colorful=1.1, stroke=8),
    'roof-slate': dict(to='#606672', colorful=1.4, stroke=9),
    'wood-floor': dict(to='#ad7a4a', colorful=1.7, stroke=5, flat=.1),
    'parquet': dict(to='#a06b3e', colorful=1.4, stroke=5, flat=.2),
    'marble': dict(to='#d6d1ca', colorful=1.5, stroke=5, flat=.1),
    'checker': dict(to='#93837a', colorful=1.2, stroke=7),
    'concrete-floor': dict(to='#8c8f92', colorful=1.7, stroke=8, flat=.1),
    'carpet': dict(to='#4a5a82', colorful=1.2, stroke=4),
    'carpet-light': dict(to='#cfc1a2', colorful=1.1, stroke=5),
    'metal-worn': dict(to='#7c7674', colorful=1.4, stroke=7),
    'metal-tread': dict(to='#8b8e96', colorful=1, stroke=5),
    'rust': dict(to='#985835', colorful=2.2, stroke=8, flat=0),
}

A = np.array([[.4122214708, .5363325363, .0514459929], [.2119034982, .6806995451, .1073969566], [.0883024619, .2817188376, .6299787005]])
B = np.array([[.2104542553, .7936177850, -.0040720468], [1.9779984951, -2.4285922050, .4505937099], [.0259040371, .7827717662, -.8086757660]])
def lab(c): return np.cbrt(np.maximum(c, 0) @ A.T) @ B.T
def rgb(l): return ((l @ np.linalg.inv(B).T) ** 3) @ np.linalg.inv(A).T
def srgb(v): v = np.clip(v, 0, 1); return np.where(v <= .0031308, v * 12.92, 1.055 * v ** (1 / 2.4) - .055)
def light(v): return np.where(v <= .04045, v / 12.92, ((v + .055) / 1.055) ** 2.4)

def around(a, kernel):
    """Folded with a kernel around the middle, as the picture repeats."""
    k = np.fft.rfft2(np.fft.ifftshift(kernel)); return np.stack([np.fft.irfft2(np.fft.rfft2(a[..., i]) * k, a.shape[:2]) for i in range(a.shape[2])], 2)

def grid(n):
    v = np.arange(n) - n // 2; return np.meshgrid(v, v)

def blur(a, r):
    x, y = grid(len(a)); k = np.exp(-(x * x + y * y) / (2 * r * r)); return around(a, k / k.sum())

def strokes(l, r, sharp=8, parts=8):
    """Each place takes the colour of the calmest of the parts around it."""
    x, y = grid(len(l)); d = np.hypot(x, y); at = np.arctan2(y, x); top = 0; under = 0
    for p in range(parts):
        off = (at - p * 2 * np.pi / parts + np.pi) % (2 * np.pi) - np.pi
        k = np.exp(-(d / r) ** 2 * 2) * (d <= r) * np.clip(1.25 - np.abs(off) / (np.pi / parts) * .6, 0, 1) ; k /= k.sum()
        m = around(l, k); s = np.sqrt(np.maximum(around(l * l, k) - m * m, 0)).sum(2, keepdims=True)
        w = 1 / (s + 2e-3) ** sharp; top = top + m * w; under = under + w
    return top / under

def paint(color, normal, size=512, stroke=9, flat=.35, colorful=1.25, bright=1.12, hue=0, soft=1.6, bumps=1., tint=(1, 1, 1), to=None):
    a = np.asarray(Image.open(color).convert('RGB')).astype(float) / 255; l = lab(light(a) * np.array(tint))
    if stroke: l = strokes(l, stroke)
    mid = l.mean((0, 1)); l = mid + (l - mid) * (1 - flat * .5); wide = blur(l, 60); l = l - (wide - mid) * flat                  # Less uneven.
    if to is not None: l = l + lab(light(np.array([int(to[i:i + 2], 16) for i in (1, 3, 5)]) / 255.)[None])[0] - mid
    else:
        l[..., 0] *= bright ** (1 / 3); t = np.radians(hue); u, v = l[..., 1] * colorful, l[..., 2] * colorful
        l[..., 1], l[..., 2] = u * np.cos(t) - v * np.sin(t), u * np.sin(t) + v * np.cos(t)
    c = rgb(l); n = np.asarray(Image.open(normal).convert('RGB')).astype(float) / 127.5 - 1
    slope = n[..., :2] / np.maximum(n[..., 2:], .05); slope = blur(slope, soft) * bumps
    n = np.dstack([slope, np.ones(slope.shape[:2])]); k = len(a) // size; half = lambda a: a.reshape(size, k, size, k, -1).mean((1, 3))
    c = srgb(half(c)); n = half(n); n /= np.linalg.norm(n, axis=2, keepdims=True); return c, n * .5 + .5

def save(c, n, out):
    os.makedirs(out, exist_ok=True); q = lambda a: Image.fromarray(np.uint8(np.round(np.clip(a, 0, 1) * 255)))
    q(c).save(out + '/color.webp', quality=88, method=6); q(n).save(out + '/normal.jpg', quality=85, subsampling=0, optimize=True)
    return [os.path.getsize(out + f) // 1024 for f in ('/color.webp', '/normal.jpg')]

def go(name):
    c, n = paint(f'{sys.argv[1]}/{name}/color.webp', f'{sys.argv[1]}/{name}/normal.jpg', **LOOKS[name])
    return name, save(c, n, f'{sys.argv[2]}/{name}')

if __name__ == '__main__':
    from multiprocessing import Pool
    with Pool(4) as pool:
        for done in pool.imap(go, sys.argv[3:] or LOOKS): print(*done, 'KB')
