"""The pictures of an interface in several colours: `python3 skin.py PACK OUT_IMAGES OUT_THEMES`. PACK is Kenney's UI
Pack Adventure, of which the metal corners and the ribbon are. The rest is drawn here in its manner, four times as large
and then made small: a dark line, a frame that light falls on, and a bottom that buttons stand on.
"""
import colorsys
import sys

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter

FINE = 4
SIDE = (560, 560)


def rgb(text):
    return tuple(int(text[i:i + 2], 16) for i in (0, 2, 4))


def mix(a, b, part):
    return tuple(round(x + (y - x) * part) for x, y in zip(a, b))


def light(color, by):
    return mix(color, (255, 255, 255) if by > 0 else (20, 8, 30), abs(by))


class Sheet:
    """Places parts in rows, with an empty edge around each."""

    def __init__(self):
        self.image = Image.new("RGBA", SIDE)
        self.x = self.y = 2
        self.high = 0

    def put(self, part):
        if self.x + part.width + 2 > SIDE[0]:
            self.x, self.y, self.high = 2, self.y + self.high + 4, 0
        assert self.y + part.height + 2 <= SIDE[1], "the sheet is full"
        at = (self.x, self.y)
        self.image.paste(part, at)
        self.x += part.width + 4
        self.high = max(self.high, part.height)
        return at


def shape(size, box, radius):
    """A mask, four times as large as the part."""
    mask = Image.new("L", (size[0] * FINE, size[1] * FINE))
    box = [round(v * FINE) for v in box]
    if box[2] - box[0] > 1 and box[3] - box[1] > 1:
        ImageDraw.Draw(mask).rounded_rectangle((box[0], box[1], box[2] - 1, box[3] - 1), max(radius, 0) * FINE, 255)
    return mask


def inset(box, by):
    by = (by,) * 4 if isinstance(by, (int, float)) else by
    return (box[0] + by[0], box[1] + by[1], box[2] - by[2], box[3] - by[3])


def fall(size, top, bottom, box):
    """A colour that changes from the top of a box to its bottom."""
    y = (np.arange(size[1] * FINE) / FINE - box[1]) / max(box[3] - box[1], 1)
    y = np.clip(y, 0, 1)[:, None, None]
    line = np.array(top)[None, None] * (1 - y) + np.array(bottom)[None, None] * y
    return Image.fromarray(np.broadcast_to(line, (size[1] * FINE, size[0] * FINE, 3)).round().astype("uint8"))


class Part:
    def __init__(self, width, height):
        self.size = (width, height)
        self.image = Image.new("RGBA", (width * FINE, height * FINE))
        self.box = (0, 0, width, height)

    def fill(self, box, radius, top, bottom=None):
        mask = shape(self.size, box, radius)
        color = fall(self.size, top, bottom or top, box).convert("RGBA")
        self.lay(color, mask)
        return self

    def lay(self, color, mask):
        color.putalpha(mask)
        self.image = Image.alpha_composite(self.image, color)

    def shade(self, box, radius, color, strength, deep, down=0):
        """A shadow that falls from the edge into the box."""
        mask = shape(self.size, box, radius)
        inner = shape(self.size, inset(box, (deep * 0.5, deep * 0.5 + down, deep * 0.5, deep * 0.5 - down)), radius)
        soft = ImageChops.invert(inner.filter(ImageFilter.GaussianBlur(deep * FINE * 0.45)))
        soft = ImageChops.multiply(soft, mask).point(lambda v: round(v * strength))
        self.lay(Image.new("RGBA", mask.size, color + (255,)), soft)
        return self

    def cut(self, box, radius):
        """A hole."""
        alpha = ImageChops.subtract(self.image.getchannel("A"), shape(self.size, box, radius))
        self.image.putalpha(alpha)
        return self

    def line(self, points, color, width):
        mask = Image.new("L", self.image.size)
        draw = ImageDraw.Draw(mask)
        points = [(x * FINE, y * FINE) for x, y in points]
        draw.line(points, 255, round(width * FINE), joint="curve")
        for x, y in (points[0], points[-1]):
            r = width * FINE / 2
            draw.ellipse((x - r, y - r, x + r, y + r), fill=255)
        self.lay(Image.new("RGBA", mask.size, color + (255,)), mask)
        return self

    def done(self):
        # Colours must not darken where they fade.
        data = np.asarray(self.image).astype(float) / 255
        data[..., :3] *= data[..., 3:]
        wide, high = self.size
        small = data.reshape(high, FINE, wide, FINE, 4).mean((1, 3))
        small[..., :3] /= np.maximum(small[..., 3:], 1e-6)
        return Image.fromarray((small.clip(0, 1) * 255).round().astype("uint8"))


def button(face, line, state="", lip=8, size=(64, 62), radius=15):
    part = Part(*size)
    if state == "over":
        face = brighter(face)
    drop = 5 if state == "down" else 0
    box = inset(part.box, (0, drop, 0, 0))
    part.fill(box, radius, line)
    box = inset(box, 4)
    part.fill(box, radius - 4, light(face, -0.32))
    box = inset(box, (0, 0, 0, lip - drop))
    if state == "down":
        face = light(face, -0.1)
    part.fill(box, radius - 4, light(face, 0.34 if state != "down" else 0.08))
    part.fill(inset(box, (0, 3, 0, 0)), radius - 4, light(face, 0.08), light(face, -0.06))
    return part.done()


def panel(p, corners):
    part = Part(128, 128)
    box = inset(part.box, 4)
    part.fill(box, 14, p["line"])
    box = inset(box, 4)
    part.fill(box, 10, light(p["frame"], 0.3), light(p["frame"], -0.18))
    part.fill(inset(box, (2, 3, 2, 2)), 8, p["frame"])
    # Grain, along each side.
    grain = light(p["frame"], -0.13)
    for by in (5.5, 9):
        ring = Part(128, 128).fill(inset(box, by), 6, grain).cut(inset(box, by + 1.2), 5)
        part.image = Image.alpha_composite(part.image, ring.image)
    box = inset(box, 13)
    part.fill(box, 6, p["line"])
    box = inset(box, 3)
    part.fill(box, 4, p["paper"])
    part.shade(box, 4, p["shade"], 0.42, 9, 1.5)
    done = part.done()
    if corners:
        done.alpha_composite(corners)
    return done


def popup(p):
    part = Part(64, 64)
    part.fill(part.box, 14, p["line"])
    part.fill(inset(part.box, 4), 10, p["frame"])
    part.fill(inset(part.box, 8), 7, light(p["paper"], 0.12))
    return part.done()


def well(p, size, radius, fill, frame=0, edge=None):
    part = Part(*size)
    part.fill(part.box, radius, edge or p["line"])
    box = inset(part.box, 4)
    if frame:
        part.fill(box, radius - 4, light(p["frame"], 0.25), light(p["frame"], -0.1))
        part.fill(inset(box, (2, 2, 2, 2)), radius - 6, p["frame"])
        box = inset(box, frame)
        part.fill(box, radius - 4 - frame / 2, p["line"])
        box = inset(box, 3)
    part.fill(box, max(radius - 4 - frame, 3), fill)
    part.shade(box, max(radius - 4 - frame, 3), p["shade"], 0.5, 7, 2)
    return part


def chosen(p):
    part = Part(88, 88)
    part.fill(part.box, 20, p["line"])
    part.fill(inset(part.box, 3), 17, light(p["glow"], 0.35), p["glow"])
    part.fill(inset(part.box, 10), 12, p["line"])
    return part.cut(inset(part.box, 13), 9).done()


def tab(p, is_open):
    part = Part(64, 60)
    paper = light(p["paper"], 0.1) if is_open else mix(p["paper"], p["face"], 0.32)
    part.fill(part.box, 14, p["line"])
    part.fill(inset(part.box, 4), 10, light(paper, 0.2))
    part.fill(inset(part.box, (4, 7, 4, 4)), 10, paper)
    if is_open:
        part.fill((4, 47, 60, 56), 6, p["primary"])
        part.fill((4, 44, 60, 50), 0, paper)
    return part.done()


def fill():
    part = Part(32, 24)
    part.fill(part.box, 9, (196,) * 3)
    part.fill((0, 0, 32, 17), 9, (232,) * 3)
    part.fill((4, 3.5, 28, 8), 2.2, (255,) * 3)
    return part.done()


def knob(p):
    part = Part(46, 48)
    part.fill(part.box, 23, p["line"])
    part.fill((4, 4, 42, 44), 19, light(p["knob"], -0.3))
    part.fill((4, 4, 42, 40), 18, light(p["knob"], 0.4))
    part.fill((4, 6.5, 42, 40), 17, p["knob"])
    return part.done()


def recolored(image, take, to):
    """The pixels that `take` chooses get another colour, and keep how light they are among themselves."""
    data = np.asarray(image).astype(float)
    chosen = take(data) & (data[..., 3] > 0)
    grey = data[..., 0] * 0.3 + data[..., 1] * 0.59 + data[..., 2] * 0.11
    if chosen.any():
        middle = np.median(grey[chosen & (data[..., 3] > 250)])
        part = (grey / middle)[..., None]
        color = np.array(to, float)[None, None] * np.minimum(part, 1) + np.maximum(part - 1, 0) * 70
        data[..., :3] = np.where(chosen[..., None], color, data[..., :3])
    return Image.fromarray(data.clip(0, 255).round().astype("uint8"))


def brighter(color):
    return tuple(min(255, round(c * 1.12 + 8)) for c in color)


def ribbon(pack, p):
    image = Image.open(f"{pack}/PNG/Double/banner_classic_curtain.png").convert("RGBA")
    image = recolored(image, lambda d: d[..., 0] - d[..., 2] > 60, p["ribbon"])
    image = image.crop(image.getbbox())
    # It hangs through. Its middle is stretched, so the curve has to be even there: each column moves a little.
    data, out = np.asarray(image), np.zeros((image.height + 4, image.width, 4), "uint8")
    top = np.array([np.argmax(column > 128) for column in data[..., 3].T], float)
    smooth = np.polyval(np.polyfit(np.arange(24, image.width - 24), top[24:-24], 2), np.arange(image.width))
    for x in range(image.width):
        far = min(x, image.width - 1 - x)
        by = 9 * np.sin(min(far / 170, 1) * np.pi / 2) - (smooth[x] - smooth[0])
        # Between two rows of pixels.
        low, part = int(np.floor(by)), by - np.floor(by)
        column = data[:, x].astype(float)
        column[:, :3] *= column[:, 3:] / 255
        moved = np.zeros((image.height + 4, 4))
        for shift, share in ((low, 1 - part), (low + 1, part)):
            rows = np.arange(image.height) + shift
            inside = (rows >= 0) & (rows < len(moved))
            moved[rows[inside]] += column[inside] * share
        moved[:, :3] /= np.maximum(moved[:, 3:] / 255, 1e-3)
        out[:, x] = moved.clip(0, 255).round()
    image = Image.fromarray(out)
    image = image.crop(image.getbbox())
    left, right = image.crop((0, 0, 176, image.height)), image.crop((image.width - 176, 0, image.width, image.height))
    middle = image.crop((image.width // 2 - 16, 0, image.width // 2 + 16, image.height))
    return left, middle, right, image


THEMES = {
    "wood": dict(
        line="5f3f22", frame="b5793c", paper="fbe8c4", shade="8a5a28", face="98602d", primary="4f7c25", danger="bb3d32",
        ribbon="b8443a", knob="f0dcb4", glow="ffc93c", metal=None, sunken="ecd3a2", slot="d8b57e", text="4b2f18",
        muted="7d5b38", on_accent="fff8e6", accent="47721f", good="3c7420", warn="96540a", bad="b03328", focus="2f7fd6"),
    "iron": dict(
        line="26303b", frame="8194a8", paper="44525f", shade="10181f", face="617386", primary="2c6fbb", danger="bd3f38",
        ribbon="2c6fbb", knob="c9d5e0", glow="5fc3ff", metal="8fa5b9", sunken="2f3a45", slot="36424e", text="f3f7fa",
        muted="c6d2dd", on_accent="ffffff", accent="2c6fbb", good="7fe096", warn="ffbe62", bad="ffa399", focus="ffd45e"),
    # Its accent is gold, since numbers and icons in this colour also lie on buttons and panels, and those are violet. What
    # stands on the accent stands on the ribbon too, and is dark there. So the tick on dark red has a colour of its own.
    "royal": dict(
        line="26123d", frame="d79a3c", paper="43306b", shade="180a2c", face="7550b8", primary="b5306a", danger="c2382f",
        ribbon="e2ae45", knob="ffe2a0", glow="ffd65a", metal="e2ae45", sunken="2e1f4d", slot="352456", text="fbf3ff",
        muted="c6b2e2", on_accent="2b1546", mark="ffffff", accent="ffe7a6", good="7fdc8b", warn="ffb648", bad="ff7f95", focus="6fe0ff"),
    "frost": dict(
        line="1f4263", frame="6fb7e0", paper="eef8ff", shade="4a86b0", face="3079b4", primary="f49539", danger="c93b43",
        ribbon="b85c0a", knob="ffffff", glow="ffb52e", metal="9fc3de", sunken="d3e9f6", slot="bcdcef", text="1d3d5c",
        muted="4f7596", on_accent="ffffff", accent="ab5705", good="237a49", warn="a05606", bad="c43541", focus="7a4fd8"),
}


def main():
    pack, images, themes = sys.argv[1:]
    for name, colors in THEMES.items():
        p = {key: rgb(value) if value else None for key, value in colors.items()}
        sheet, parts = Sheet(), {}

        def add(key, image, edge, out=(0, 0, 0, 0), over=None, down=None, color=None):
            entry = [f"at = {[*sheet.put(image), *image.size]}", f"edge = {list(edge)}"]
            if any(out):
                entry.append(f"out = {list(out)}")
            for word, other in (("over", over), ("down", down)):
                if other:
                    assert other.size == image.size
                    entry.append(f"{word} = {list(sheet.put(other))}")
            if color:
                entry.append('color = "#%02x%02x%02x"' % color)
            parts[key] = "{ " + ", ".join(entry) + " }"

        metal = Image.open(f"{pack}/PNG/Double/panel_brown_dark_corners_a.png").convert("RGBA")
        data = np.asarray(metal).copy()
        data[data[..., 0] > data[..., 2]] = 0
        metal = Image.fromarray(data)
        if p["metal"]:
            metal = recolored(metal, lambda d: d[..., 3] > 0, p["metal"])
        add("panel", panel(p, metal), (44,) * 4, (6,) * 4)
        left, middle, right, whole = ribbon(pack, p)
        banner = Image.new("RGBA", (176 * 2 + 32, whole.height))
        for x, image in ((0, left), (176, middle), (208, right)):
            banner.paste(image, (x, 0))
        add("title", banner, (176, 8, 176, 8), (0, 0, 0, 26))
        for key, face in (("button", p["face"]), ("primary", p["primary"]), ("danger", p["danger"]), ("colored", (250,) * 3)):
            line = p["line"] if key != "colored" else (110,) * 3
            line = mix(line, light(face, -0.62), 0.6) if key in ("primary", "danger") else line
            add(key, button(face, line), (20, 20, 20, 26), (0,) * 4, button(face, line, "over"),
                button(face, line, "down"), face if key in ("primary", "danger") else None)
        add("popup", popup(p), (20,) * 4)
        add("field", well(p, (48, 48), 12, p["sunken"]).done(), (18,) * 4)
        add("slot", well(p, (72, 72), 14, p["slot"], 6).done(), (26,) * 4)
        add("chosen", chosen(p), (28,) * 4, (6,) * 4)
        add("tab", tab(p, False), (20,) * 4)
        add("tabbed", tab(p, True), (20,) * 4)
        box = lambda radius: well(p, (48, 48), radius, p["sunken"], 0)
        add("tick", box(13).done(), (16,) * 4)
        add("ticked", box(13).fill((4, 4, 44, 44), 9, light(p["primary"], 0.1), p["primary"]).line(
            [(14, 25), (21, 32), (34, 17)], p.get("mark") or p["on_accent"], 6).done(), (16,) * 4)
        add("dot", box(24).done(), (0,) * 4)
        add("dotted", box(24).fill((13, 13, 35, 35), 11, light(p["primary"], 0.15), p["primary"]).done(), (0,) * 4)
        add("switch", well(p, (72, 52), 26, mix(p["sunken"], p["line"], 0.35)).done(), (26, 25, 26, 25))
        add("switched", well(p, (72, 52), 26, p["primary"]).done(), (26, 25, 26, 25))
        add("knob", knob(p), (0,) * 4)
        add("track", well(p, (40, 24), 12, light(mix(p["sunken"], p["line"], 0.62), -0.2)).done(), (12, 11, 12, 11))
        add("fill", fill(), (10, 9, 10, 9), (-4,) * 4)
        used = sheet.image.crop((0, 0, SIDE[0], sheet.y + sheet.high + 2))
        used.save(f"{images}/{name}.webp", lossless=True, method=6, exact=False)
        write(f"{themes}/{name}.toml", name, colors, parts)
        print(name, used.size)


def write(path, name, colors, parts):
    title = {"wood": "Wood and parchment", "iron": "Grey iron", "royal": "Violet with gold", "frost": "Ice, white and blue"}
    text = f"# {title[name]}. Made by art/skin.py. Colours, sizes and times can be changed here as in every theme.\n[colors]\n"
    c = colors
    scrim = {"wood": "2a180890", "iron": "0a0f14a8", "royal": "12061fb0", "frost": "0e2c44a0"}[name]
    for key, value in (("surface", c["paper"]), ("raised", c["face"]), ("sunken", c["sunken"]),
                       ("line", c["line"] + "66"), ("text", c["text"]), ("muted", c["muted"]), ("accent", c["accent"]),
                       ("on_accent", c["on_accent"]), ("good", c["good"]), ("warn", c["warn"]), ("bad", c["bad"]),
                       ("focus", c["focus"]), ("scrim", scrim), ("shadow", "00000070")):
        text += f'{key} = "#{value}"\n'
    text += "\n[space]\npadding = 26\ncontrol = 42\n\n[radius]\ncontrol = 8\npanel = 12\n"
    text += f'\n[pictures]\nimage = "sprites/ui/{name}.webp"\ndensity = 2\n'
    text += "".join(f"{key} = {value}\n" for key, value in parts.items())
    open(path, "w").write(text)


main()
