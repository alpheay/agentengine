"""The table and the candle: `python3 table.py OUT`. Drawn here from nothing: boards with their grain, and a candle in a
dish, in the thick lines of the beings.
"""
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

out = sys.argv[1]
rng = np.random.RandomState(5)
W, H = 2048, 1024


def noise(w, h, cx, cy, seed):
    """Soft noise from -1 to 1, `cx` and `cy` pixels from one hill to the next."""
    r = np.random.RandomState(seed)
    small = (r.rand(int(h / cy) + 3, int(w / cx) + 3) * 255).astype("uint8")
    big = Image.fromarray(small).resize((int(small.shape[1] * cx), int(small.shape[0] * cy)), Image.BICUBIC)
    return np.asarray(big, float)[:h, :w] / 127.5 - 1


tone = np.zeros((H, W))
base = np.zeros((H, W, 3))
light, dark = np.array([164, 104, 60.]), np.array([112, 64, 36.])
rows = [0, 118, 246, 362, 494, 610, 742, 858, 986, 1100]
for number, (top, end) in enumerate(zip(rows, rows[1:])):
    end = min(end, H)
    high = end - top
    # Two or three boards in a row, one after the other.
    cuts = [0] + sorted(rng.randint(300, W - 300, 1 + number % 2).tolist()) + [W]
    for piece, (left, right) in enumerate(zip(cuts, cuts[1:])):
        wide, seed = right - left, number * 10 + piece
        y = np.linspace(0, 1, high)[:, None] * np.ones((1, wide))
        bend = noise(wide, high, 420, 90, seed) * 0.35 + noise(wide, high, 130, 40, seed + 500) * 0.08
        rings = np.sin((y + bend) * (22 + rng.rand() * 14))
        grain = 0.30 * rings + 0.40 * noise(wide, high, 260, 5, seed + 1000) + 0.22 * noise(wide, high, 70, 2.2, seed + 2000)
        part = 0.52 + 0.20 * grain + rng.uniform(-0.13, 0.13)
        # The edges are worn and catch the light above, and there is a gap between two boards.
        d = np.minimum(np.arange(high), high - 1 - np.arange(high))[:, None]
        e = np.minimum(np.arange(wide), wide - 1 - np.arange(wide))[None, :]
        edge = np.minimum(d, e)
        part = part + 0.16 * np.exp(-((edge - 5) / 3.) ** 2) * (np.arange(high)[:, None] < high / 2) - 0.55 * np.exp(-(edge / 2.6) ** 2)
        tone[top:end, left:right] = part
t = np.clip(tone, 0, 1)[..., None]
base = dark + (light - dark) * t
base *= 0.35 + 0.65 * np.clip(tone * 2.6, 0, 1)[..., None]
Image.fromarray(np.clip(base, 0, 255).astype("uint8")).save(f"{out}/table.webp", quality=72, method=6)

# The candle, four times as large and then made smaller.
K = 4
img = Image.new("RGBA", (256 * K, 320 * K))
d = ImageDraw.Draw(img)
INK = (43, 38, 48, 255)


def shape(kind, box, fill, line=7):
    box = [v * K for v in box]
    grown = [box[0] - line * K, box[1] - line * K, box[2] + line * K, box[3] + line * K]
    if kind == "oval":
        d.ellipse(grown, fill=INK), d.ellipse(box, fill=fill)
    else:
        d.rounded_rectangle(grown, 16 * K, fill=INK), d.rounded_rectangle(box, 11 * K, fill=fill)


shape("oval", [18, 214, 238, 300], (176, 116, 44, 255))
d.ellipse([v * K for v in [28, 214, 228, 286]], fill=(214, 152, 62, 255))
d.ellipse([v * K for v in [50, 222, 206, 272]], fill=(170, 108, 40, 255))
shape("box", [92, 84, 164, 256], (240, 222, 186, 255))
d.rounded_rectangle([v * K for v in [140, 84, 164, 256]], 11 * K, fill=(214, 184, 140, 255))
d.ellipse([v * K for v in [80, 238, 176, 270]], fill=(232, 210, 170, 255))
# Wax that runs down.
for x, y, r in [(100, 134, 9), (118, 116, 8), (150, 150, 9)]:
    d.rounded_rectangle([v * K for v in [x - r, 90, x + r, y]], r * K, fill=(255, 243, 214, 255))
d.ellipse([v * K for v in [92, 74, 164, 100]], fill=(255, 246, 220, 255))
d.ellipse([v * K for v in [108, 80, 148, 94]], fill=(250, 214, 140, 255))
d.line([v * K for v in [128, 88, 128, 70]], fill=INK, width=5 * K)
img.resize((256, 320), Image.LANCZOS).save(f"{out}/candle.webp", quality=88, method=6)
