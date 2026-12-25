"""The pictures of the playful look: `python3 playful.py`. It writes ../assets/sprites/ui/playful.webp and prints the
lines of `[pictures]` in ../assets/ui/playful.toml. Everything is a thick round line with a bright face in it, that
stands on a darker edge and goes down when it is pressed. Drawn four times as large, then made small.
"""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

FINE = 4
SIDE = 512
LINE = (51, 38, 92)
CREAM = (255, 247, 230)
WHITE = (255, 255, 255)
YELLOW = (255, 201, 61)
LILAC = (201, 187, 255)
CORAL = (255, 140, 120)
PINK = (200, 50, 126)
MINT = (92, 214, 160)


def mix(a, b, part):
    return tuple(round(x + (y - x) * part) for x, y in zip(a, b))


class Part:
    def __init__(self, width, height):
        self.size = (width, height)
        self.image = Image.new("RGBA", (width * FINE, height * FINE))

    def box(self, box, radius, color):
        """A round box: left, top, right, bottom."""
        mask = Image.new("L", self.image.size)
        x0, y0, x1, y1 = (round(v * FINE) for v in box)
        if x1 - x0 > 1 and y1 - y0 > 1:
            ImageDraw.Draw(mask).rounded_rectangle((x0, y0, x1 - 1, y1 - 1), radius * FINE, 255)
        return self.lay(mask, color)

    def shape(self, points, color):
        mask = Image.new("L", self.image.size)
        ImageDraw.Draw(mask).polygon([(x * FINE, y * FINE) for x, y in points], 255)
        return self.lay(mask, color)

    def stroke(self, points, width, color):
        mask = Image.new("L", self.image.size)
        draw = ImageDraw.Draw(mask)
        points = [(x * FINE, y * FINE) for x, y in points]
        draw.line(points, 255, round(width * FINE), joint="curve")
        for x, y in (points[0], points[-1]):
            r = width * FINE / 2
            draw.ellipse((x - r, y - r, x + r, y + r), fill=255)
        return self.lay(mask, color)

    def lay(self, mask, color):
        alpha = color[3] if len(color) > 3 else 255
        layer = Image.new("RGBA", mask.size, tuple(color[:3]) + (255,))
        layer.putalpha(mask.point(lambda v: v * alpha // 255))
        self.image = Image.alpha_composite(self.image, layer)
        return self

    def done(self):
        # Colours must not darken where they fade.
        data = np.asarray(self.image).astype(float) / 255
        data[..., :3] *= data[..., 3:]
        wide, high = self.size
        small = data.reshape(high, FINE, wide, FINE, 4).mean((1, 3))
        small[..., :3] /= np.maximum(small[..., 3:], 1e-6)
        return Image.fromarray((small.clip(0, 1) * 255).round().astype("uint8"))


def button(face, state=""):
    """Stands on an edge of 10, of which 7 are gone while it is pressed."""
    part, down = Part(72, 72), 7 if state == "down" else 0
    if state == "over":
        face = mix(face, WHITE, 0.35)
    part.box((0, down, 72, 72), 26, LINE)
    part.box((5, 5 + down, 67, 67), 21, mix(face, LINE, 0.38))
    part.box((5, 5 + down, 67, 57 + min(down, 5)), 21, mix(face, WHITE, 0.55))
    part.box((5, 9 + down, 67, 57 + min(down, 5)), 20, face)
    return part.done()


def panel():
    part = Part(144, 144)
    part.box((0, 0, 144, 144), 44, LINE)
    part.box((6, 6, 138, 132), 38, WHITE)
    part.box((6, 6, 138, 138), 38, mix(CREAM, LINE, 0.22))
    part.box((6, 6, 138, 130), 38, WHITE)
    return part.box((13, 13, 131, 124), 31, CREAM).done()


def ribbon():
    """Behind the title of a dialog. Its ends hang behind the middle."""
    part = Part(320, 112)
    for flip in (False, True):
        side = lambda points: [(320 - x if flip else x, y) for x, y in points]
        end = side([(4, 26), (84, 26), (84, 100), (4, 100), (26, 63)])
        part.stroke(end + end[:1], 9, LINE).shape(end, mix(PINK, LINE, 0.3))
        fold = side([(46, 84), (84, 84), (84, 104)])
        part.stroke(fold + fold[:1], 5, LINE).shape(fold, mix(PINK, LINE, 0.65))
    part.box((40, 2, 280, 88), 20, LINE)
    part.box((46, 8, 274, 82), 15, mix(PINK, WHITE, 0.35))
    return part.box((46, 12, 274, 82), 14, PINK).done()


def plain(size, radius, line, face, width=4, color=LINE):
    part = Part(*size)
    part.box((0, 0, *size), radius, color)
    return part.box((width, width, size[0] - width, size[1] - width), radius - width, face).done()


def tick(on):
    part = Part(52, 52)
    part.box((0, 0, 52, 52), 17, LINE).box((5, 5, 47, 47), 12, MINT if on else WHITE)
    if on:
        part.stroke([(15, 27), (23, 35), (37, 18)], 7, LINE)
    return part.done()


def dot(on):
    part = Part(52, 52)
    part.box((0, 0, 52, 52), 26, LINE).box((5, 5, 47, 47), 21, MINT if on else WHITE)
    if on:
        part.box((17, 17, 35, 35), 9, LINE)
    return part.done()


def knob():
    part = Part(52, 56)
    part.box((0, 0, 52, 56), 26, LINE).box((5, 5, 47, 51), 21, mix(YELLOW, LINE, 0.3))
    return part.box((5, 5, 47, 46), 20, mix(YELLOW, WHITE, 0.5)).box((5, 8, 47, 46), 19, YELLOW).done()


def tab(on):
    part = Part(72, 64)
    if not on:
        return part.box((4, 8, 68, 60), 24, (*mix(LILAC, WHITE, 0.4), 255)).done()
    part.box((0, 4, 72, 64), 26, LINE)
    return part.box((5, 9, 67, 59), 21, LILAC).done()


def chosen():
    part = Part(96, 96).box((0, 0, 96, 96), 30, LINE).box((3, 3, 93, 93), 27, YELLOW)
    ring = part.image
    hole = Part(96, 96).box((10, 10, 86, 86), 20, LINE).image.getchannel("A")
    alpha = Image.fromarray(np.minimum(np.asarray(ring.getchannel("A")), 255 - np.asarray(hole)))
    ring.putalpha(alpha)
    part.image = ring
    return part.done()


PARTS = [
    ("panel", panel(), (48, 48, 48, 52), (6, 6, 6, 8), None),
    ("title", ribbon(), (112, 8, 112, 8), (0, 2, 0, 24), None),
    ("button", [button(LILAC, s) for s in ("", "over", "down")], (30, 28, 30, 34), None, LILAC),
    ("primary", [button(YELLOW, s) for s in ("", "over", "down")], (30, 28, 30, 34), None, YELLOW),
    ("danger", [button(CORAL, s) for s in ("", "over", "down")], (30, 28, 30, 34), None, CORAL),
    ("colored", [button((236, 236, 240), s) for s in ("", "over", "down")], (30, 28, 30, 34), None, None),
    ("popup", plain((72, 72), 24, LINE, WHITE, 5), (26, 26, 26, 26), None, None),
    ("field", plain((60, 60), 22, LINE, WHITE, 4, mix(LILAC, LINE, 0.35)), (24, 24, 24, 24), None, None),
    ("slot", plain((72, 72), 22, LINE, mix(CREAM, LILAC, 0.5), 4, mix(LILAC, LINE, 0.35)), (24, 24, 24, 24), None, None),
    ("chosen", chosen(), (32, 32, 32, 32), (6, 6, 6, 6), None),
    ("tab", tab(False), (30, 26, 30, 26), None, None),
    ("tabbed", tab(True), (30, 26, 30, 26), None, None),
    ("tick", tick(False), (18, 18, 18, 18), None, None),
    ("ticked", tick(True), (18, 18, 18, 18), None, None),
    ("dot", dot(False), (0, 0, 0, 0), None, None),
    ("dotted", dot(True), (0, 0, 0, 0), None, None),
    ("switch", plain((84, 52), 26, LINE, (226, 219, 246), 5), (26, 25, 26, 25), None, None),
    ("switched", plain((84, 52), 26, LINE, MINT, 5), (26, 25, 26, 25), None, None),
    ("knob", knob(), (0, 0, 0, 0), None, None),
    ("track", plain((44, 28), 14, LINE, (226, 219, 246), 5), (14, 13, 14, 13), None, None),
    ("fill", plain((36, 28), 12, WHITE, WHITE, 0, WHITE), (12, 12, 12, 12), (-5, -5, -5, -5), None),
]


def main():
    here = Path(__file__).resolve().parent.parent / "assets" / "sprites" / "ui"
    sheet, x, y, high = Image.new("RGBA", (SIDE, SIDE)), 2, 2, 0

    def put(image):
        nonlocal x, y, high
        if x + image.width + 2 > SIDE:
            x, y, high = 2, y + high + 4, 0
        assert y + image.height + 2 <= SIDE, "the sheet is full"
        sheet.paste(image, (x, y))
        at, x, high = (x, y), x + image.width + 4, max(high, image.height)
        return at

    for name, images, edge, out, color in PARTS:
        images = images if isinstance(images, list) else [images]
        places = [put(image) for image in images]
        line = f"{name} = {{ at = {[*places[0], *images[0].size]}, edge = {list(edge)}"
        if out:
            line += f", out = {list(out)}"
        if len(places) > 1:
            line += f", over = {list(places[1])}, down = {list(places[2])}"
        if color:
            line += ', color = "#%02x%02x%02x"' % color
        print(line + " }")
    sheet.save(here / "playful.webp", lossless=True, method=6)


main()
