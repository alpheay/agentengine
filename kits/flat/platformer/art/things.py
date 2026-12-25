"""Everything else in a level: `python3 things.py PACK OUT`. Tiles, things to collect, doors, flags, signs, plants.

One picture with a name for every part. What moves is drawn anew from the shapes of the pack: coins turn, flags wave,
water and lava flow, springs swing, flames burn, doors open.
"""
import math
import os
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from shapes import LINE, TAU, mix, outlined, picture, polygon, ranges, read, rgb, shifted, turned, with_points  # noqa: E402

SIDE = 128
ACROSS = 16
WAVES = 12
HEAD = """\
# What a platformer has besides its ground, 128 pixels for each unit. A sprite shows a part by its name, as in
# `sprite = {{ image = "sprites/platformer/things.webp", frame = "gem-red" }}`, and moves with a clip, such as `coin-gold`.
# In a tile map, the names of the terrains below are tiles: `rows` with a legend of `S = "1:spikes"`.
pixels_per_unit = 128
filter = "smooth"
"""
# What tiles are. Things that nobody can walk through are solid.
SOLID = ['box', 'box-coin', 'box-coin-on', 'box-alert', 'box-alert-on', 'box-plank', 'box-planks', 'box-dark', 'box-glow',
         'bricks', 'bricks-grey', 'block-blue', 'block-green', 'block-red', 'block-yellow', 'block-spikes',
         'lock-blue', 'lock-green', 'lock-red', 'lock-yellow']
LEDGE = ['bridge', 'bridge-logs']
STATIC = {
    # our name: the file of the pack
    'box': 'block_empty', 'box-coin': 'block_coin', 'box-coin-on': 'block_coin_active', 'box-alert': 'block_exclamation',
    'box-alert-on': 'block_exclamation_active', 'box-plank': 'block_plank', 'box-planks': 'block_planks',
    'box-dark': 'block_strong_empty', 'box-glow': 'block_strong_empty_active',
    'bricks': 'bricks_brown', 'bricks-grey': 'bricks_grey',
    'block-blue': 'block_blue', 'block-green': 'block_green', 'block-red': 'block_red', 'block-yellow': 'block_yellow',
    'block-spikes': 'block_spikes',
    'lock-blue': 'lock_blue', 'lock-green': 'lock_green', 'lock-red': 'lock_red', 'lock-yellow': 'lock_yellow',
    'bridge': 'bridge', 'bridge-logs': 'bridge_logs', 'ladder-top': 'ladder_top', 'ladder': 'ladder_middle',
    'ladder-foot': 'ladder_bottom', 'chain': 'chain', 'rope': 'rope', 'rope-top': 'rop_attached',
    'spikes': 'spikes', 'weight': 'weight', 'window': 'window', 'fence': 'fence', 'fence-broken': 'fence_broken',
    'hill': 'hill', 'hill-top': 'hill_top', 'hill-smile': 'hill_top_smile', 'rock': 'rock', 'snow-heap': 'snow',
    'bush': 'bush', 'cactus': 'cactus', 'grass': 'grass', 'grass-purple': 'grass_purple',
    'mushroom': 'mushroom_brown', 'mushroom-red': 'mushroom_red',
    'sign': 'sign', 'sign-exit': 'sign_exit', 'sign-left': 'sign_left', 'sign-right': 'sign_right',
    'gem-blue': 'gem_blue', 'gem-green': 'gem_green', 'gem-red': 'gem_red', 'gem-yellow': 'gem_yellow',
    'key-blue': 'key_blue', 'key-green': 'key_green', 'key-red': 'key_red', 'key-yellow': 'key_yellow',
    'heart': 'heart', 'star': 'star', 'bomb': 'bomb', 'bomb-flash': 'bomb_active', 'fireball': 'fireball',
    'lever-left': 'lever_left', 'lever': 'lever', 'lever-right': 'lever_right', 'torch-off': 'torch_off',
    'switch-blue': 'switch_blue', 'switch-blue-down': 'switch_blue_pressed', 'switch-green': 'switch_green',
    'switch-green-down': 'switch_green_pressed', 'switch-red': 'switch_red', 'switch-red-down': 'switch_red_pressed',
    'switch-yellow': 'switch_yellow', 'switch-yellow-down': 'switch_yellow_pressed',
    'piece': 'brick_brown', 'piece-turned': 'brick_brown_diagonal', 'piece-grey': 'brick_grey',
    'piece-grey-turned': 'brick_grey_diagonal', 'flag-off': 'flag_off',
    'hud-heart': 'hud_heart', 'hud-heart-half': 'hud_heart_half', 'hud-heart-empty': 'hud_heart_empty', 'hud-coin': 'hud_coin',
    'hud-key-blue': 'hud_key_blue', 'hud-key-green': 'hud_key_green', 'hud-key-red': 'hud_key_red', 'hud-key-yellow': 'hud_key_yellow',
    'hud-hero-green': 'hud_player_green', 'hud-hero-pink': 'hud_player_pink', 'hud-hero-purple': 'hud_player_purple',
    'hud-hero-yellow': 'hud_player_yellow', 'hud-hero-beige': 'hud_player_beige',
}
FLAGS = {'red': ('#E54341', '#BC2423', '#F17575'), 'blue': ('#419FDD', '#366FBF', '#8FCAF0'),
         'green': ('#2CC987', '#1AA074', '#59F0B0'), 'yellow': ('#FABA2D', '#E28F2B', '#FFD751')}


def coins(source, kind, count=8):
    """A turning coin has a thickness, and its line stays as wide."""
    front = read(f'{source}/Vector/Tiles/coin_{kind}.svg')[1:]
    edge = front[1]['fill'][3]
    back = tuple(round(c * .82) for c in edge)
    out = []
    for i in range(count):
        a = math.pi * i / count
        c, thick = math.cos(a), 3.6 * math.sin(a)
        s = -1 if c < 0 else 1
        squeezed = [turned(shape, (31.65, 32), 0, max(abs(c), .02)) for shape in front]
        far, near = shifted(squeezed[0], -thick * s, 0), [shifted(x, thick * s, 0) for x in squeezed]
        far['fill'] = back
        corners = near[0]['parts'][0]
        left, right = corners[:, 0].min(), corners[:, 0].max()
        # The rim, between both sides.
        band = polygon([p for x in (far, near[0]) for p in x['parts'][0]], back)
        hull = sorted({(round(x, 2), round(y, 2)) for x, y in band['parts'][0]})
        band = polygon(convex(hull), edge if abs(c) < .05 else back)
        shine = [polygon([(29.6, 17), (33.6, 17), (33.6, 30), (29.6, 30)], front[2]['fill'])] if abs(c) < .05 else near
        assert right > left or abs(c) < .05
        out.append(picture(outlined([band] + shine)))
    return out


def convex(points):
    def half(points):
        line = []
        for p in points:
            while len(line) > 1 and (line[-1][0] - line[-2][0]) * (p[1] - line[-2][1]) <= (line[-1][1] - line[-2][1]) * (p[0] - line[-2][0]):
                line.pop()
            line.append(p)
        return line[:-1]
    return half(points) + half(points[::-1])


def flow(source, name, surface, count=WAVES):
    """Bands that move against each other, each by a whole tile in one round, so that it goes on without a seam."""
    shapes = read(f'{source}/Vector/Tiles/{name}.svg')
    layers = []
    for k, shape in enumerate(shapes):
        top = min(p[:, 1].min() for p in shape['parts'])
        ahead = 1 if surface and top < 9 else -1 if surface or k == 0 else 1
        layers.append((np.array(picture([shape], empty=shape['fill'])), ahead))
    out = []
    for i in range(count):
        whole = Image.new('RGBA', (SIDE, SIDE), shapes[0]['fill'] + (0,))
        for pixels, ahead in layers:
            whole = Image.alpha_composite(whole, Image.fromarray(np.roll(pixels, round(SIDE * i / count) * ahead, 1)))
        out.append(whole)
    return out


def filled(images, below):
    """Between the bands that move apart nothing may be open: there is the colour of the water."""
    out = []
    for image in images:
        pixels = np.array(image)
        seen = pixels[..., 3]
        first = np.argmax(seen > 0, 0)      # Where it begins in each column.
        solid = np.zeros_like(pixels)
        solid[..., :3], solid[..., 3] = below, 255
        rows = np.arange(pixels.shape[0])[:, None]
        solid[rows < first + 2] = 0
        out.append(Image.alpha_composite(Image.fromarray(solid), image))
    return out


def flag(colour, count=8):
    plain, dark, light = (rgb(c) for c in FLAGS[colour])
    out = []
    for i in range(count):
        t = i / count

        def wave(x):
            part = (x - 16) / 46
            return 9.5 + (.6 + 3.6 * part) * math.sin(TAU * (part * .95 - t)) + 1.5 * part
        xs = [16 + 44 * k / 30 - 1.6 * (k / 30) * (1 + math.sin(TAU * (.9 - t))) for k in range(31)]
        cloth = polygon([(x, wave(x)) for x in xs] + [(x, wave(x) + 32) for x in xs[::-1]], plain)
        shapes = [polygon([(4, 9), (7, 4), (13, 4), (16, 9), (16, 80), (4, 80)], rgb('#DE7E4F')),
                  polygon([(4, 9), (7, 4), (13, 4), (16, 9), (16, 12), (4, 12)], rgb('#EE9366')), cloth]
        # Where the cloth goes up it is in the light, and where it goes down in the shade. Each stripe reaches to the end
        # and lies on the one before, so that there is no gap.
        for a in range(30):
            rise = (wave(xs[a]) - wave(xs[a + 1])) / (xs[a + 1] - xs[a]) * 1.6
            shade = mix(plain, light if rise > 0 else dark, min(1, abs(rise)))
            rest = xs[a:]
            shapes.append(polygon([(x, wave(x)) for x in rest] + [(x, wave(x) + 32) for x in rest[::-1]], shade))
        shapes += [polygon([(16, wave(16)), (20, wave(20)), (20, wave(20) + 32), (16, wave(16) + 32)], dark),
                   polygon([(4, 16), (16, 16), (16, 24), (4, 24)], plain), polygon([(4, 32), (16, 32), (16, 40), (4, 40)], plain)]
        line = outlined(shapes[:3])[0]
        out.append(picture([line] + shapes))
    return out


def torch(source, count=8):
    shapes = read(f'{source}/Vector/Tiles/torch_on_a.svg')
    shapes[2]['parts'] = [max(shapes[2]['parts'], key=len)]     # Without the hole for the inner flame, which moves.
    out = []
    for i in range(count):
        t = i / count

        def blow(late, high, tall):
            def move(p):
                up = ((40 - p[:, 1]) / 40).clip(0, 1.2)
                q = p.copy()
                q[:, 0] += high * up * np.sin(TAU * (up * .8 - t - late))
                q[:, 1] = 40 - (40 - p[:, 1]) * (1 + tall * math.sin(TAU * (t + late)))
                return q
            return move
        out.append(picture([with_points(s, blow((0, .15, .3)[k - 2], (4.5, 3.4, 1.8)[k - 2], (.04, .07, .1)[k - 2])) if 2 <= k <= 4 else s
                            for k, s in enumerate(shapes)], (0, -6, 64, 70)).crop((0, 12, 128, 140)))
    return out


def spring(source):
    """At rest, pressed together, thrown out, and back. How far the plate is from its highest place, in units."""
    shapes = read(f'{source}/Vector/Tiles/spring_out.svg')
    coil, plate = [shapes[k] for k in (1, 2, 6, 7)], [shapes[4], shapes[3]]
    foot = shapes[5]
    out = []
    for down in (19, 26, 9, -3, 2, 0, 3, 9, 15):
        part = (64 - 28 - down) / (64 - 28)
        squeezed = [with_points(s, lambda p: np.stack([p[:, 0], 64 - (64 - p[:, 1]) * part], 1)) for s in coil]
        moved = [shifted(s, 0, down) for s in (shapes[3], shapes[4])]
        out.append(picture([outlined(squeezed + [foot] + moved)[0]] + squeezed + [foot] + moved, (0, -4, 64, 68)).crop((0, 8, 128, 136)))
    return out


def door(source):
    """Two tiles high. The leaf turns to the back: it gets narrow, and shows its edge."""
    d = lambda name: read(f'{source}/Vector/Tiles/{name}.svg')
    up = lambda shapes, y: [shifted(s, 0, y) for s in shapes]
    frame = up(d('door_open_top'), 0) + up(d('door_open'), 64)
    top, low = d('door_closed_top'), d('door_closed')
    leaf = up(top[3:], 0) + up([low[k] for k in (0, 1, 4, 5, 6)], 64)
    out = []
    for wide in (1, .93, .76, .52, .28, .12, 0):
        shapes = list(frame)
        if wide:
            shapes.append(with_points(leaf[1], lambda p: np.stack([14 + (p[:, 0] - 14) * wide + 3 * (1 - wide), p[:, 1]], 1)))
            shapes[-1]['fill'] = rgb('#9F5438')
            shapes += [with_points(s, lambda p: np.stack([14 + (p[:, 0] - 14) * wide, p[:, 1]], 1)) for s in leaf]
        # The stones of the frame lie over it.
        out.append(picture(shapes, (0, 0, 64, 128)))
    return out


def main(source, out):
    cells, clips = {}, {}

    def clip(name, pictures, rest, order=None):
        for i, image in enumerate(pictures):
            cells[f'{name}-{i:02}'] = image
        clips[name] = ([f'{name}-{i:02}' for i in (order or range(len(pictures)))], rest)
    for name, file in STATIC.items():
        cells[name] = Image.open(f'{source}/Sprites/Tiles/Double/{file}.png').convert('RGBA')
    loop, once = 'fps = {}, mode = "loop"', 'fps = {}, mode = "once"'
    clip('door', door(source), once.format(16))
    for kind in ('gold', 'silver', 'bronze'):
        clip('coin-' + kind, coins(source, kind), loop.format(12))
    clip('water-top', filled(flow(source, 'water_top', True), rgb('#82CEFF')), loop.format(8))
    clip('water', filled(flow(source, 'water', False), rgb('#82CEFF')), loop.format(8))
    clip('lava-top', filled(flow(source, 'lava_top', True), rgb('#FF9935')), loop.format(5))
    clip('lava', filled(flow(source, 'lava', False), rgb('#FF9935')), loop.format(5))
    for colour in FLAGS:
        clip('flag-' + colour, flag(colour), loop.format(12))
    clip('torch', torch(source), loop.format(14))
    clip('spring', spring(source), once.format(30), [1, 2, 3, 4, 5, 5, 6, 7, 8, 0])
    clips['door-shut'] = (clips['door'][0][::-1], once.format(16))
    clips['bomb'] = (['bomb', 'bomb-flash'], loop.format(8))
    # Those with two tiles first, then all others in their order.
    order = sorted(cells, key=lambda n: (-cells[n].height, n))
    spot, x, y, high = {}, 0, 0, 0
    for name in order:
        w, h = cells[name].size
        if x + w > ACROSS * SIDE:
            x, y, high = 0, y + high, 0
        spot[name] = (x, y, w, h)
        x, high = x + w, max(high, h)
    whole = Image.new('RGBA', (ACROSS * SIDE, y + high), LINE + (0,))
    for name, place in spot.items():
        whole.paste(cells[name], place[:2])
    whole.save(f'{out}/things.webp', lossless=True, quality=100, method=6)
    number = {name: i for i, name in enumerate(sorted(cells))}
    with open(f'{out}/things.toml', 'w') as text:
        text.write(HEAD.format())
        for name in ('ladder-top', 'ladder', 'ladder-foot', 'chain', 'rope', 'rope-top'):
            text.write(f'terrains.{name} = {{ kind = "one", tiles = ["{name}"], tags = ["ladder"] }}\n')
        for name in SOLID + LEDGE:
            text.write(f'terrains.{name} = {{ kind = "one", tiles = ["{name}"], tags = ["solid"] }}\n')
        text.write('terrains.spikes = { kind = "one", tiles = ["spikes"], tags = ["spikes"] }\n')
        for name in ('water-top', 'water', 'lava-top', 'lava'):
            text.write(f'terrains.{name} = {{ kind = "one", tiles = ["{name}-00"], tags = ["{name[:5].strip("-")}"] }}\n')
        for name in STATIC:
            if name not in SOLID + LEDGE + ['spikes', 'ladder-top', 'ladder', 'ladder-foot', 'chain', 'rope', 'rope-top'] and not name.startswith(('hud', 'piece')):
                text.write(f'terrains.{name} = {{ kind = "one", tiles = ["{name}"] }}\n')
        moving = ', '.join(f'{number[name + "-00"]} = "{name}"' for name in ('water-top', 'water', 'lava-top', 'lava'))
        text.write(f'\nmoving = {{ {moving} }}\n\n')
        for name, (frames, rest) in clips.items():
            text.write(f'clips.{name} = {{ frames = "{ranges([number[f] for f in frames])}", {rest} }}\n')
        text.write('\n[frames]\n' + '\n'.join(f'{n} = {list(spot[n])}' for n in sorted(cells)) + '\n')
    print('things', whole.size, len(cells), os.path.getsize(f'{out}/things.webp'))


if __name__ == '__main__':
    main(*sys.argv[1:3])
