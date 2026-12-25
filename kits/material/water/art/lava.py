"""lava.py OUT_FOLDER: a crust with glowing cracks that repeats without a seam. Made from nothing.
color.webp, normal.jpg and glow.webp, which says where it shines."""
import sys, os
import numpy as np
np.seterr(all='ignore')
from PIL import Image

N, OUT = 1024, sys.argv[1]
rng = np.random.default_rng(3); yy, xx = np.mgrid[0:N, 0:N] / N

def noise(low, high, seed):
    """Waves between these two, as many in the whole picture. From about -2 to 2."""
    r = np.random.default_rng(seed); k = np.fft.fftfreq(N, 1 / N); d = np.hypot(*np.meshgrid(k, k)); d[0, 0] = 1
    h = np.fft.ifft2(np.where((d >= low) & (d <= high), d ** -1.6, 0) * np.exp(2j * np.pi * r.random((N, N)))).real; return h / h.std()

def plates(count, seed, bend):
    """How far it is to the edge between two plates, and which plate it is."""
    r = np.random.default_rng(seed); p = r.random((count, 2)); x, y = (xx + bend[0]) % 1, (yy + bend[1]) % 1
    first = np.full((N, N), 9.); second = first.copy(); own = np.zeros((N, N), int)
    for i, (a, b) in enumerate(p):
        d = np.hypot((x - a + .5) % 1 - .5, (y - b + .5) % 1 - .5); near = d < first
        second = np.where(near, first, np.minimum(second, d)); own = np.where(near, i, own); first = np.where(near, d, first)
    return second - first, r.random(count)[own]

step = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))
bend = [noise(2, 14, 5) * .012, noise(2, 14, 6) * .012]
big, shade = plates(26, 1, bend); small, _ = plates(120, 2, bend); wide = .5 + .5 * np.tanh(noise(1, 4, 7))       # Cracks are wide in some places.
crust = step(.004 + .030 * wide, .022 + .055 * wide, big); fine = step(.002, .014, small) * .5 + .5; rough = noise(12, 90, 8)
height = crust * (.75 + .25 * fine) + .035 * rough * crust + .10 * (shade - .5) * crust
heat = np.clip(1 - crust * 1.02, 0, 1) + .28 * (1 - step(.0, .010, small)) * wide * crust; heat = np.clip(heat * (.86 + .10 * noise(3, 20, 9)), 0, 1)
ramp = lambda t, *c: np.stack([np.interp(t, np.linspace(0, 1, len(c)), [k[i] for k in c]) for i in range(3)], 2)
glow = ramp(heat, (0, 0, 0), (.42, .05, .02), (.92, .22, .03), (1., .50, .08), (1., .80, .30))
stone = np.array([.235, .190, .185]) * (1 + .22 * (shade - .5) + .10 * rough + .18 * (fine - .75))[..., None]
color = stone * crust[..., None] + ramp(heat, (.2, .1, .08), (.6, .2, .08), (.9, .4, .1)) * (1 - crust[..., None])
dx, dy = [(np.roll(height, -1, a) - np.roll(height, 1, a)) * 9 for a in (1, 0)]
n = np.dstack([-dx, dy, np.ones((N, N))]); half = lambda a: a.reshape(N // 2, 2, N // 2, 2, 3).mean((1, 3)); n = half(n); n /= np.linalg.norm(n, axis=2, keepdims=True)
os.makedirs(OUT, exist_ok=True); q = lambda a: Image.fromarray(np.uint8(np.round(np.clip(a, 0, 1) * 255)))
q(half(color)).save(OUT + '/color.webp', quality=85, method=6); q(half(glow)).save(OUT + '/glow.webp', quality=85, method=6); q(n * .5 + .5).save(OUT + '/normal.jpg', quality=85, subsampling=0, optimize=True)
print([os.path.getsize(OUT + f) // 1024 for f in ('/color.webp', '/glow.webp', '/normal.jpg')], 'KB')
