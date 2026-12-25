"""Cards out of parts: `python3 cards.py PACK OUT`. PACK is Mechanized Magic by dumivid. Its parts are made small, the
ribbon is straightened so that a name can be written on it, and some get other colours. Shadow, glow and the ground
behind a picture are drawn here.
"""
import colorsys
import os
import sys

import numpy as np
from PIL import Image, ImageFilter

K = .36             # Of the size in the pack. A card is 308 pixels wide.
GAP = 3


def read(source, name):
    return Image.open(f'{source}/{name}.png').convert('RGBA')


def small(image, k=K):
    """Smaller, without the colour of what cannot be seen."""
    a = np.asarray(image, float)
    a = np.concatenate([a[..., :3] * a[..., 3:] / 255, a[..., 3:]], 2)
    size = (max(1, round(image.width * k)), max(1, round(image.height * k)))
    parts = [np.asarray(Image.fromarray(a[..., i].astype('float32')).resize(size, Image.LANCZOS), float) for i in range(4)]
    alpha = parts[3].clip(0, 255)
    rgb = np.stack([np.where(alpha > .5, p * 255 / np.maximum(alpha, .5), 40) for p in parts[:3]], 2)
    return Image.fromarray(np.concatenate([rgb, alpha[..., None]], 2).clip(0, 255).round().astype('uint8'))


def cut(image):
    return image.crop(image.getchannel('A').point(lambda v: 255 if v > 4 else 0).getbbox())


def tinted(image, hue, more=1., light=1., only=None):
    """Another hue for all that has a colour. `more` is how strong it is."""
    a = np.asarray(image, float) / 255
    high, low = a[..., :3].max(2), a[..., :3].min(2)
    strong = np.where(high > 0, (high - low) / np.maximum(high, 1e-6), 0)
    if only is not None:
        strong = np.full_like(strong, only)
    strong = (strong * more).clip(0, 1)
    base = np.array(colorsys.hsv_to_rgb(hue / 360, 1, 1))
    value = (high * light).clip(0, 1)[..., None]
    rgb = value * (1 - strong[..., None] * (1 - base))
    return Image.fromarray((np.concatenate([rgb, a[..., 3:]], 2) * 255).round().astype('uint8'))


def straight(image):
    """The ribbon without its bend: each column moves up or down until the middle of the band lies on one line."""
    a = np.asarray(image, float)
    h, w = a.shape[:2]
    # The middle of the band in the drawing. The ends that hang behind it keep their form.
    xs = [0, 205, 250, 300, 350, 400, 500, 600, 700, 800, 860, w]
    ys = [236, 236, 207, 191, 186, 187, 197, 216, 235, 246, 240, 240]
    line = np.interp(np.arange(w), xs, ys)
    wide = np.exp(-np.linspace(-2.2, 2.2, 61) ** 2)
    line = np.convolve(np.pad(line, 30, 'edge'), wide / wide.sum(), 'valid')
    by = line - 215
    y = np.mgrid[0:h, 0:w][0] + by[None, :]
    low = np.floor(y).astype(int)
    part = (y - low)[..., None]
    pre = np.concatenate([a[..., :3] * a[..., 3:] / 255, a[..., 3:]], 2)
    pad = np.pad(pre, ((60, 60), (0, 0), (0, 0)))
    x = np.mgrid[0:h, 0:w][1]
    take = lambda row: pad[(row + 60).clip(0, h + 119), x]
    out = take(low) * (1 - part) + take(low + 1) * part
    rgb = np.where(out[..., 3:] > .5, out[..., :3] * 255 / np.maximum(out[..., 3:], .5), 40)
    return Image.fromarray(np.concatenate([rgb, out[..., 3:]], 2).clip(0, 255).round().astype('uint8'))


def hollow(ring):
    """The ring around a picture: its grey face becomes a hole, and what is darker there the shadow of the ring."""
    a = np.asarray(ring, float).copy()
    y, x = np.mgrid[0:a.shape[0], 0:a.shape[1]]
    inside = np.hypot((x - 349.5) / 290, (y - 349) / 309) < 1
    value = a[..., 0]
    alpha = np.where(value > 132, (value - 132) / 123, (1 - value / 132) * .9)
    a[..., :3] = np.where(inside[..., None], np.where(value > 132, 255, 0)[..., None], a[..., :3])
    a[..., 3] = np.where(inside, alpha * 255, a[..., 3])
    return Image.fromarray(a.clip(0, 255).round().astype('uint8'))


def soft(mask, by, much):
    """A white cloud of the form of a card."""
    big = Image.new('L', (mask.width + by * 6, mask.height + by * 6), 0)
    big.paste(mask, (by * 3, by * 3))
    alpha = np.asarray(big.filter(ImageFilter.GaussianBlur(by)), float) * much
    out = Image.new('RGBA', big.size, (255, 255, 255, 0))
    out.putalpha(Image.fromarray(alpha.clip(0, 255).round().astype('uint8')))
    return out


def ground(size):
    """Behind a picture: light in the middle, and dark at the rim. White, for any tint."""
    y, x = np.mgrid[0:size, 0:size]
    r = np.hypot(x + .5 - size / 2, y + .5 - size / 2) / (size / 2)
    rays = (np.sin(np.arctan2(y - size * .56, x - size / 2) * 12) > 0) * .055 * (r > .1)
    value = (1.02 - .62 * r ** 1.7 + rays * (1 - r)).clip(0, 1) * 255
    alpha = ((1 - r) * size / 2).clip(0, 1) * 255
    return Image.fromarray(np.stack([value] * 3 + [alpha], 2).round().astype('uint8'))


def main(source, out):
    source += '/Card Sprites' if os.path.isdir(source + '/Card Sprites') else ''
    minion = lambda n: cut(read(source, f'Minion/minion ({n})'))
    bodies = {'gold': cut(small(minion(1)))}
    for name, number in (('green', 1), ('silver', 2), ('violet', 3)):
        bodies[name] = cut(small(cut(read(source, f'Minion/Alternate ({number})'))))
    bodies['red'] = tinted(bodies['gold'], 4, 1.0, .92)
    bodies['blue'] = tinted(bodies['green'], 212, 1.05, 1.22)
    gems = cut(read(source, 'Minion/minion (8)'))
    half = gems.width // 2
    red, green = cut(gems.crop((0, 0, half, gems.height))), cut(gems.crop((half, 0, gems.width, gems.height)))
    parts = dict(bodies)
    parts['plate'] = small(minion(2))
    parts['kind'] = small(minion(3))
    parts['ring'] = small(cut(hollow(read(source, 'Minion/minion (4)'))))
    parts['ribbon'] = small(cut(straight(read(source, 'Minion/minion (6)'))))
    parts['flag'] = small(minion(7))
    parts['drop-red'] = small(red)
    parts['drop-green'] = small(green)
    parts['drop-blue'] = tinted(small(green), 214, 1.1, 1.25)
    names = ['emerald', 'amber', 'ruby', 'sun', 'amethyst', 'diamond', 'star', 'nova']
    for i, name in enumerate(names):
        parts[f'gem-{name}'] = small(cut(read(source, f'_Rarity/rarity ({i + 1})')), .30)
    k = bodies['gold'].width / 924
    for name, file in (('back', 'crystal (1)'), ('back-gold', 'contrast emblem (1)'), ('back-green', 'contrast emblem (2)'),
                       ('back-violet', 'contrast emblem (3)')):
        parts[name] = small(cut(read(source, f'Card Back/{file}')), k)
    parts['ground'] = ground(250)
    form = parts['back'].getchannel('A').point(lambda v: 255 if v > 100 else 0)
    parts['glow'] = soft(form.filter(ImageFilter.MaxFilter(9)), 7, 1.25)
    half_size = (form.width // 2, form.height // 2)
    parts['shadow'] = soft(form.resize(half_size), 7, .8)

    order = sorted(parts, key=lambda n: (-parts[n].height, list(parts).index(n)))
    wide = 2048
    spot, x, y, high, used = {}, 0, 0, 0, 0
    shelves = []        # Each with its height, and how far it is full.
    for name in order:
        w, h = parts[name].size
        shelf = next((s for s in shelves if s[2] + w <= wide and s[1] >= h), None)
        if shelf is None:
            shelf = [sum(s[1] + GAP for s in shelves), h, 0]
            shelves.append(shelf)
        spot[name] = (shelf[2], shelf[0])
        shelf[2] += w + GAP
        used = max(used, shelf[2] - GAP)
    whole = Image.new('RGBA', (used, sum(s[1] + GAP for s in shelves) - GAP), (40, 40, 46, 0))
    for name, at in spot.items():
        whole.paste(parts[name], at)
    whole.save(f'{out}/cards.webp', quality=84, method=6, alpha_quality=88, exact=True)
    unit = bodies['gold'].width
    with open(f'{out}/cards.toml', 'w') as text:
        text.write('# The parts of a card. `gold green silver violet red blue` are its body, which is 1 unit wide, and `silver` takes any\n'
                   '# `tint`. `glow`, `shadow` and `ground`, which lies behind a picture, are white.\n'
                   f'pixels_per_unit = {unit}\nfilter = "smooth"\n\n[frames]\n')
        for name in parts:
            text.write(f'{name} = [{spot[name][0]}, {spot[name][1]}, {parts[name].width}, {parts[name].height}]\n')
    print(whole.size, os.path.getsize(f'{out}/cards.webp'), {n: p.size for n, p in parts.items()})


if __name__ == '__main__':
    main(*sys.argv[1:3])
