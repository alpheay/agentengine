"""Pictures out of the shapes in Kenney's drawings: moved, turned and squashed, with an outer line that stays as thick."""
import math
import os
import sys

import numpy as np
from PIL import Image, ImageDraw

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../hero/art'))
from puppet import LINE, flatten, line, mix, read, rgb  # noqa: E402,F401

TAU = 2 * math.pi


def with_points(shape, move):
    """The shape with all of its corners moved, and its gradient too."""
    new = dict(shape, parts=[move(np.asarray(part, float)) for part in shape['parts']])
    if len(shape['fill']) == 4:
        a, b, first, last = shape['fill']
        a, b = move(np.array([a, b], float))
        new['fill'] = (tuple(a), tuple(b), first, last)
    return new


def centre(shape):
    all = np.concatenate(shape['parts'])
    return (all.min(0) + all.max(0)) / 2


def carried(shape, move, part=1.):
    """Goes where `move` takes its centre, and keeps its form."""
    at = centre(shape)
    by = (move(at[None])[0] - at) * part
    return with_points(shape, lambda p: p + by)


def turned(shape, around, degrees, wide=1., high=1.):
    c, s = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
    around = np.array(around, float)

    def move(p):
        p = (p - around) * (wide, high)
        return np.stack([p[:, 0] * c - p[:, 1] * s, p[:, 0] * s + p[:, 1] * c], 1) + around
    return with_points(shape, move)


def shifted(shape, x, y):
    return with_points(shape, lambda p: p + (x, y))


def polygon(points, fill):
    return {'fill': fill, 'opaque': 1., 'parts': [np.array(points, float)]}


def outlined(shapes, wide=4.):
    """With one dark line around them all."""
    around = {'fill': LINE, 'opaque': 1., 'parts': [part for s in shapes for part in s['parts']], 'grow': wide}
    return [around] + list(shapes)


def picture(shapes, box=(0, 0, 64, 64), scale=2., fine=4, empty=LINE):
    """Draws from back to front. `box` is what can be seen, in units of the drawings: left, top, width, height."""
    left, top, wide, high = box
    k = scale * fine
    size = (round(wide * k), round(high * k))
    colour, seen = Image.new('RGB', size, empty), Image.new('L', size, 0)
    for shape in shapes:
        mask = Image.new('L', size, 0)
        for part in shape['parts']:
            corners = [((x - left) * k, (y - top) * k) for x, y in part]
            if len(corners) < 3:
                continue
            if shape.get('grow'):
                pen = ImageDraw.Draw(mask)
                pen.polygon(corners, fill=255)
                line(pen, corners + corners[:1], shape['grow'] * k)
            else:
                one = Image.new('L', size, 0)
                ImageDraw.Draw(one).polygon(corners, fill=255)
                mask = Image.fromarray(np.array(mask) ^ np.array(one))
        area = mask.getbbox()
        if area is None:
            continue
        mask = mask.crop(area)
        if shape['opaque'] < 1:
            mask = mask.point(lambda v: round(v * shape['opaque']))
        if len(shape['fill']) == 4:
            (ax, ay), (bx, by), first, last = shape['fill']
            y, x = np.mgrid[area[1]:area[3], area[0]:area[2]] / k
            dx, dy = bx - ax, by - ay
            along = np.clip(((x + left - ax) * dx + (y + top - ay) * dy) / max(dx * dx + dy * dy, 1e-6), 0, 1)[..., None]
            fill = np.array(first) * (1 - along) + np.array(last) * along
            colour.paste(Image.fromarray(fill.round().astype('uint8'), 'RGB'), area[:2], mask)
        else:
            colour.paste(shape['fill'], area, mask)
        seen.paste(255, area, mask)
    small = (round(wide * scale), round(high * scale))
    # Only what can be seen counts for the colour of an edge.
    weight = np.array(seen, float)[..., None] / 255
    whole = np.array(colour, float)
    half = lambda a: a.reshape(small[1], fine, small[0], fine, -1).mean((1, 3))
    share = half(weight)
    out = np.where(share > 0, half(whole * weight) / np.maximum(share, 1e-6), empty)
    out = np.concatenate([out, share * 255], 2).round().astype('uint8')
    return Image.fromarray(out, 'RGBA')


def ranges(numbers):
    """Frames as text: `0-5, 8`."""
    parts, i = [], 0
    while i < len(numbers):
        k, by = i, 0
        if i + 1 < len(numbers) and abs(numbers[i + 1] - numbers[i]) == 1:
            by = numbers[i + 1] - numbers[i]
            while k + 1 < len(numbers) and numbers[k + 1] - numbers[k] == by:
                k += 1
        parts.append(f'{numbers[i]}-{numbers[k]}' if k > i else str(numbers[i]))
        i = k + 1
    return ', '.join(parts)


def pack(file, about, clips, at, box, scale=2., quality=80, wide=1024, gap=2, more=''):
    """Writes the frames of all clips into one picture, and the text beside it.

    `clips` has for each name a list of pictures and the rest of its line. `at` is the point of the drawing where the
    entity is. A picture that comes twice is kept once.
    """
    pictures, places, seen, lines = [], [], {}, []
    for name, (frames, rest) in clips.items():
        numbers = []
        for frame in frames:
            key = frame.tobytes()
            if key not in seen:
                seen[key] = len(pictures)
                around = frame.getchannel('A').point(lambda v: 255 if v > 2 else 0).getbbox() or (0, 0, 2, 2)
                pictures.append(frame.crop(around))
                places.append(around)
            numbers.append(seen[key])
        lines.append(f'clips.{name} = {{ frames = "{ranges(numbers)}", {rest} }}')
    order = sorted(range(len(pictures)), key=lambda i: (-pictures[i].height, i))
    x = y = high = used = 0
    spot = {}
    for i in order:
        w, h = pictures[i].size
        if x + w > wide:
            x, y, high = 0, y + high + gap, 0
        spot[i] = (x, y)
        x, high = x + w + gap, max(high, h)
        used = max(used, x - gap)
    whole = Image.new('RGBA', (used, y + high), LINE + (0,))
    for i, place in spot.items():
        whole.paste(pictures[i], place)
    whole.save(file + '.webp', quality=quality, method=6, alpha_quality=80, exact=True)
    frames, pivots = [], []
    for i, one in enumerate(pictures):
        w, h = one.size
        px, py = (at[0] - box[0]) * scale - places[i][0], (at[1] - box[1]) * scale - places[i][1]
        frames.append(f'f{i:02} = [{spot[i][0]}, {spot[i][1]}, {w}, {h}]')
        pivots.append(f'f{i:02} = [{px / w:.4f}, {1 - py / h:.4f}]')
    with open(file + '.toml', 'w') as text:
        text.write(f'{about}pixels_per_unit = 128\nfilter = "smooth"\n{more}\n' + '\n'.join(lines))
        text.write('\n\n[frames]\n' + '\n'.join(frames) + '\n\n[pivots]\n' + '\n'.join(pivots) + '\n')
    return whole.size, os.path.getsize(file + '.webp')
