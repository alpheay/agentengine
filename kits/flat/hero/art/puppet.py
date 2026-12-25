"""A puppet made of the shapes that Kenney has drawn for the hero of the New Platformer Pack.

`Puppet(folder, colour)` reads the SVG files of one colour. `draw(pose)` gives a picture of it in that pose: the body,
the helmet and the face are the shapes of the author, moved, turned and squashed. Arms and legs are strokes between a
joint and an end, as thick as his. Only Pillow and numpy are needed.

All places are those of the drawings: 128 x 128, y goes down, the ground is at 123.5 and the middle at 64.
"""
import math
import re

import numpy as np
from PIL import Image, ImageDraw

LINE = (0x35, 0x35, 0x41)
FINE = 8    # Pixels of the drawing board for one unit of the SVG files.
DOWN = 4    # So many of them become one pixel of the picture: it has 2 for each unit.
LEFT, TOP, WIDE, HIGH = -16, 8, 168, 136     # What is drawn, in units.
LIMB = 6.1


def rgb(text):
    return tuple(int(text[k:k + 2], 16) for k in (1, 3, 5))


def mix(a, b, part):
    return tuple(round(x + (y - x) * part) for x, y in zip(a, b))


def flatten(path):
    """The corners of a path of M, L and Q, each part of it for itself."""
    words = re.findall(r'[MLQ]|-?[\d.]+(?:e-?\d+)?', path)
    parts, i, what, at = [], 0, '', None
    number = lambda k: np.array([float(words[k]), float(words[k + 1])])
    while i < len(words):
        if words[i] in 'MLQ':
            what, i = words[i], i + 1
        if what == 'Q':
            bend, to = number(i), number(i + 2)
            i += 4
            for t in np.linspace(0, 1, 13)[1:]:
                parts[-1].append((1 - t) ** 2 * at + 2 * t * (1 - t) * bend + t * t * to)
            at = to
        else:
            at, i = number(i), i + 2
            if what == 'M':
                parts.append([at])
                what = 'L'
            else:
                parts[-1].append(at)
    return [np.array(part) for part in parts]


def read(file):
    """The filled shapes of a drawing, from back to front: a colour or a gradient, how opaque, and the corners."""
    text = open(file).read()
    gradients = {}
    for one in re.finditer(r'<linearGradient([^>]*)>(.*?)</linearGradient>', text, re.S):
        matrix = [float(x) for x in re.search(r'matrix\(([^)]*)\)', one.group(1)).group(1).split()]
        stops = [rgb(c) for c in re.findall(r'stop-color="(#\w+)"', one.group(2))]
        x, y, dx, dy = matrix[4], matrix[5], matrix[0] * 819.2, matrix[1] * 819.2
        gradients[re.search(r'id="(\w+)"', one.group(1)).group(1)] = ((x - dx, y - dy), (x + dx, y + dy), stops[0], stops[-1])
    shapes = []
    for one in re.finditer(r'<path([^>]*)/>', text):
        fill = re.search(r'fill="([^"]*)"', one.group(1)).group(1)
        opaque = re.search(r'fill-opacity="([\d.]+)"', one.group(1))
        shapes.append({
            'fill': gradients[fill[5:-1]] if fill.startswith('url') else rgb(fill),
            'opaque': float(opaque.group(1)) if opaque else 1.,
            'parts': flatten(re.search(r' d="([^"]*)"', one.group(1)).group(1)),
        })
    return shapes


def middle(parts):
    all = np.concatenate(parts)
    return (all.min(0) + all.max(0)) / 2


class Board:
    """Everything inside the outer line is opaque, so one mask is enough for how much can be seen."""

    def __init__(self):
        size = (WIDE * FINE, HIGH * FINE)
        self.colour = Image.new('RGB', size, LINE)
        self.seen = Image.new('L', size, 0)

    def place(self, points):
        return [((x - LEFT) * FINE, (y - TOP) * FINE) for x, y in points]

    def mask(self, parts, grow=0.):
        """The inside of all parts. Where two lie on each other is a hole, unless they grow."""
        whole = Image.new('L', self.seen.size, 0)
        for points in parts:
            corners = self.place(points)
            if len(corners) < 3:
                continue
            if grow:
                pen = ImageDraw.Draw(whole)
                pen.polygon(corners, fill=255)
                line(pen, corners + corners[:1], grow * FINE)
            else:
                one = Image.new('L', whole.size, 0)
                ImageDraw.Draw(one).polygon(corners, fill=255)
                whole = Image.fromarray(np.array(whole) ^ np.array(one))
        return whole

    def stroke(self, points, radius):
        whole = Image.new('L', self.seen.size, 0)
        line(ImageDraw.Draw(whole), self.place(points), radius * FINE)
        return whole

    def paint(self, mask, fill, opaque=1.):
        box = mask.getbbox()
        if box is None:
            return
        mask = mask.crop(box)
        if opaque < 1:
            mask = mask.point(lambda v: round(v * opaque))
        if len(fill) == 4:
            (ax, ay), (bx, by), first, last = fill
            y, x = np.mgrid[box[1]:box[3], box[0]:box[2]] / FINE
            dx, dy = bx - ax, by - ay
            along = np.clip(((x + LEFT - ax) * dx + (y + TOP - ay) * dy) / max(dx * dx + dy * dy, 1e-6), 0, 1)[..., None]
            colours = np.array(first) * (1 - along) + np.array(last) * along
            self.colour.paste(Image.fromarray(colours.round().astype('uint8'), 'RGB'), box[:2], mask)
        else:
            self.colour.paste(fill, box, mask)

    def picture(self):
        small = (WIDE * FINE // DOWN, HIGH * FINE // DOWN)
        picture = self.colour.resize(small, Image.BOX).convert('RGBA')
        picture.putalpha(self.seen.resize(small, Image.BOX))
        return picture


def line(pen, points, radius):
    for (ax, ay), (bx, by) in zip(points, points[1:]):
        # `pen.line` rounds its width, and the edge would have steps.
        long = math.hypot(bx - ax, by - ay)
        if long > 0:
            x, y = (ay - by) / long * radius, (bx - ax) / long * radius
            pen.polygon([(ax + x, ay + y), (bx + x, by + y), (bx - x, by - y), (ax - x, ay - y)], fill=255)
    for x, y in points:
        pen.ellipse([x - radius, y - radius, x + radius, y + radius], fill=255)


def limb(joint, end, bend, count=16):
    joint, end = np.array(joint, float), np.array(end, float)
    way = end - joint
    side = np.array([-way[1], way[0]]) / max(np.hypot(*way), 1e-6) * bend
    knee = (joint + end) / 2 + side
    return [(1 - t) ** 2 * joint + 2 * t * (1 - t) * knee + t * t * end for t in np.linspace(0, 1, count)]


#: Everything that a pose can say, and how the hero stands.
REST = {
    'x': 0., 'y': 0.,               # How far the body is moved.
    'turn': 0.,                     # In degrees, to the right.
    'tall': 1.,                     # Less than 1 is squashed: it gets as much wider.
    'pivot': 112.,                  # The height around which it turns and is squashed.
    'nod_x': 0., 'nod_y': 0.,       # How far the head has moved within the helmet.
    'look_x': 0., 'look_y': 0.,     # The same for the face alone.
    'face': 0.,                     # How far the face is turned within the head, to stay upright when the body lies.
    'eyes': 1.,                     # 0 is closed, and -1 laughs.
    'near_foot': (44.5, 117.4), 'far_foot': (79.5, 117.4),     # Where they are on the ground, or with `loose` feet
    'loose': 0.,                                            # from 0 to 1 how much they move with the body.
    'near_hand': (34., 101.5), 'far_hand': (94.5, 100.),    # Moves with the body.
    'near_knee': 1.5, 'far_knee': -1., 'near_elbow': 3., 'far_elbow': -3.,   # How far they bend, to either side.
    'near_hip': 50., 'far_hip': 78.,
    'fist': 1.,                     # How large the far hand is.
}


class Puppet:
    def __init__(self, folder, colour):
        shapes = {pose: read(f'{folder}/character_{colour}_{pose}.svg') for pose in ('idle', 'hit', 'climb_a')}
        idle = shapes['idle']
        self.light = next(s['fill'] for s in idle[1:5] if len(s['fill']) == 3)
        self.dark = next(s['fill'][3] for s in idle[1:5] if len(s['fill']) == 4)
        self.glass, self.egg = idle[5], idle[6]
        self.over = []          # On the helmet or on the body below it.
        self.head = []          # Moves with the head.
        self.eyes, self.mouth, self.colour = [], None, colour
        for shape in idle[7:]:
            fill, (x, y) = shape['fill'], middle(shape['parts'])
            if len(fill) == 4 or shape['opaque'] < 1:
                self.over.append(shape)
            elif fill == self.light or (y < 70 and x < 60):
                self.head.append(shape)
            elif y > 84:
                self.mouth = shape
            else:
                self.eyes.append(shape)
        self.sad = next(s for s in shapes['hit'][7:] if s['fill'] == self.mouth['fill'] and middle(s['parts'])[1] > 84)

    def draw(self, pose=None, mouth='smile', back=False):
        """`mouth` is smile, sad, open or grin. `back` shows it from behind."""
        pose = {**REST, **(pose or {})}
        board = Board()
        around = np.array([64., pose['pivot']])
        turn = math.radians(pose['turn'])
        about = lambda turn: np.array([[math.cos(turn), -math.sin(turn)], [math.sin(turn), math.cos(turn)]])
        spin, tilt = about(turn), about(math.radians(pose['face']))
        shape = spin @ np.diag([1 / math.sqrt(pose['tall']), pose['tall']])
        moved = around + (pose['x'], pose['y'])
        body = lambda points: (np.asarray(points, float) - around) @ shape.T + moved

        def head(points):
            points = np.array(points, float)
            up = np.clip((108 - points[:, 1]) / 46, 0, 1)
            points[:, 0] += pose['nod_x'] * up
            points[:, 1] += pose['nod_y'] * up
            return body(points)

        def face(points, about=None, open=1.):
            points = np.array(points, float)
            if about is not None:
                points = about + (points - about) * (1 + (1 - open) * 0.12, open)
            points = points - (64, 78)
            return head(points @ tilt.T + (64 + pose['look_x'], 78 + pose['look_y']))

        def fill(shape):
            if len(shape['fill']) == 3:
                return shape['fill']
            a, b, first, last = shape['fill']
            a, b = body([a, b])
            return a, b, first, last

        def foot(name):
            place = np.array(pose[name], float)
            return place + (body([place])[0] - place) * pose['loose']

        far = mix(self.light, self.dark, 0.45)
        limbs = []
        for name, joint, end, bend, near in (
            ('far_hand', (80.5, 95.), body([pose['far_hand']])[0], pose['far_elbow'], False),
            ('far_foot', (pose['far_hip'], 104.), foot('far_foot'), pose['far_knee'], False),
            ('near_foot', (pose['near_hip'], 104.), foot('near_foot'), pose['near_knee'], True),
            ('near_hand', (47.5, 95.), body([pose['near_hand']])[0], pose['near_elbow'], True),
        ):
            points = limb(body([joint])[0], end, bend)
            colour = self.light
            if not near:
                # Darker towards the body, which keeps the light off it.
                colour = (points[4], points[-1], self.dark, far if back is False else self.light)
            elif back:
                colour = (points[4], points[-1], self.dark, self.light)
            limbs.append((name, points, colour))

        ring = next(s for s in self.over if len(s['fill']) == 4)
        egg = [head(p) for p in self.egg['parts']]
        outer = [board.mask([body(ring['parts'][0])], 4.), board.mask(egg, 4.)]
        strokes = [(points, LIMB, colour) for _, points, colour in limbs]
        if pose['fist'] > 1:
            strokes.insert(1, (limbs[0][1][-2:], LIMB * pose['fist'], limbs[0][2]))
        outer += [board.stroke(points, radius + 4) for points, radius, _ in strokes]
        board.seen = Image.fromarray(np.maximum.reduce([np.array(mask) for mask in outer]))
        done = None
        for i, (points, radius, colour) in enumerate(strokes):
            own = board.stroke(points, radius)
            if done is not None and not (i == 1 and pose['fist'] > 1):
                # A line between two that cross.
                border = board.stroke(points, radius + 2.6)
                board.paint(Image.fromarray(np.minimum(np.array(border), done)), LINE)
            board.paint(own, colour)
            done = np.array(own) if done is None else np.maximum(done, np.array(own))
        board.paint(board.mask([body(p) for p in self.glass['parts']]), LINE)
        board.paint(board.mask(egg), self.egg['fill'])
        for one in self.head:
            board.paint(board.mask([head(p) for p in one['parts']]), one['fill'], one['opaque'])
        if not back:
            self.paint_mouth(board, face, mouth)
            for one in self.eyes:
                visor = self.colour == 'beige'
                for part in self.pairs(one['parts']):
                    about = self.eye(middle(part))
                    open = 1. if visor else pose['eyes']
                    if open > 0.25:
                        board.paint(board.mask([face(p, about, open) for p in part]), one['fill'], one['opaque'])
                    elif np.hypot(*(middle(part) - about)) < 0.5 and one is self.eyes[0]:
                        # Closed is a line: a bow that hangs, or that laughs.
                        wide, high = (4.6, 1.6) if open >= 0 else (4.6, -3.4)
                        bow = [about + (wide * t, 1 + high * (1 - t * t)) for t in np.linspace(-1, 1, 12)]
                        ink = LINE if one['fill'] == LINE else self.mouth['fill']
                        board.paint(board.stroke(face(bow), 1.35), ink)
        for one in self.over:
            board.paint(board.mask([body(p) for p in one['parts']]), fill(one), one['opaque'])
        return board.picture()

    def eye(self, near):
        """The middle of the eye that a part belongs to: its largest shape."""
        parts = [part for shape in self.eyes for part in shape['parts']]
        large = [p for p in parts if (p.max(0) - p.min(0))[0] > 7]
        return min((middle([p]) for p in large), key=lambda m: np.hypot(*(m - near)))

    @staticmethod
    def pairs(parts):
        """Parts that lie within another are holes in it."""
        groups = []
        for part in sorted(parts, key=lambda p: -np.ptp(p, 0).prod()):
            at = middle([part])
            for group in groups:
                low, high = group[0].min(0), group[0].max(0)
                if (at > low).all() and (at < high).all():
                    group.append(part)
                    break
            else:
                groups.append([part])
        return groups

    def paint_mouth(self, board, face, mouth):
        colour = self.mouth['fill']
        at = middle(self.mouth['parts'])
        if mouth == 'smile':
            return board.paint(board.mask([face(p) for p in self.mouth['parts']]), colour)
        if mouth == 'sad':
            return board.paint(board.mask([face(p) for p in self.sad['parts']]), colour)
        angles = np.linspace(0, 2 * math.pi, 40, endpoint=False)
        if mouth == 'open':
            shape = np.stack([at[0] + 3.4 * np.cos(angles), at[1] + 0.4 + 4. * np.sin(angles)], -1)
            return board.paint(board.mask([face(shape)]), colour)
        # A wide laugh: round below, almost straight above.
        half = np.linspace(0, math.pi, 24)
        shape = np.stack([at[0] + 6.2 * np.cos(half), at[1] - 2.6 + 7.2 * np.sin(half)], -1)
        board.paint(board.mask([face(shape)], 0.6), colour)
        tongue = np.stack([at[0] + 3. * np.cos(angles), at[1] + 3.2 + 1.8 * np.sin(angles)], -1)
        board.paint(board.mask([face(tongue)]), mix(colour, (0xff, 0x7a, 0x86), 0.75))
