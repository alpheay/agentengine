"""Packs what the village and the temple of this start have beside `flat/town`: `python3 adventure.py SOURCE OUT`.

SOURCE is the folder of Ninja Adventure that has `Actor`, OUT is `game/assets/sprites`. Rooms with walls that find their
edges, furniture, faces, the hero with a sword and a bow, the great frog, and icons of 16 pixels for all things of the bag.
"""
import os
import sys

from PIL import Image, ImageDraw, ImageOps

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../../flat/town/art'))
import town  # noqa: E402
from pixel import DOWN, DOWN_LEFT, DOWN_RIGHT, EDGE, LEFT, RIGHT, SUMS, UP, UP_LEFT, UP_RIGHT, Sheet, clear, save  # noqa: E402
from town import SIDES, T, Tiles, at, blob, flash  # noqa: E402

BLACK = (0x14, 0x1b, 0x1b)
FACES = {'pip': 'Character/NinjaBlue2', 'oda': 'Character/OldWoman', 'tilly': 'Character/MaskFrog', 'quill': 'Character/Noble',
         'hilda': 'Character/Woman', 'tam': 'Character/OldMan', 'master': 'Character/Master', 'ember': 'Character/Hunter',
         'finn': 'Character/OldMan2', 'nils': 'Character/Boy', 'nele': 'Character/Villager4', 'moss': 'Character/Villager3',
         'ansel': 'Character/Monk', 'yu': 'Character/Princess', 'rost': 'Character/Knight', 'broom': 'Boss/GiantFrog'}
FURNITURE = {'books': (3, 7, 1, 2), 'shelf': (4, 7, 1, 2), 'bookcase': (8, 7, 2, 2), 'shelf-wide': (10, 7, 2, 2), 'cabinet': (1, 7, 1, 2),
             'cupboard': (2, 7, 1, 2), 'dresser': (6, 7, 2, 2), 'plant': (0, 7, 1, 2), 'chair': (0, 9, 1, 1), 'jar': (2, 9, 1, 1),
             'stool': (3, 9, 1, 1), 'counter': (2, 10, 3, 1), 'stove': (4, 1, 1, 1), 'bowl': (8, 1, 1, 1), 'notice': (11, 1, 3, 1),
             'letterbox': (6, 3, 1, 2), 'curtain': (7, 9, 1, 1), 'scarecrow': (15, 0, 1, 1), 'laundry': (11, 2, 5, 2),
             'cart': (0, 3, 2, 2), 'cart-full': (2, 3, 2, 2), 'boxes': (4, 3, 2, 2), 'cat-stone': (2, 2, 1, 1), 'basket': (6, 1, 1, 1),
             'rug-straw': (13, 4, 3, 3), 'bell': (12, 0, 1, 1), 'grave': (0, 5, 1, 2), 'buns': (5, 9, 1, 1), 'anvil': (5, 10, 1, 1),
             'steps': (6, 11, 1, 1)}
BEDS = {'bed-green': (7, 0, 2, 3), 'bed-red': (0, 3, 2, 3), 'bed-blue': (7, 3, 2, 3), 'cot-red': (5, 3, 1, 2), 'cot-blue': (12, 3, 1, 2),
        'cot-green': (12, 0, 1, 2)}
CAMP = {'lantern-post': (6, 5, 1, 2), 'candle': (13, 7, 1, 1), 'campfire': (12, 5, 2, 2), 'log-table': (1, 5, 2, 2), 'keg': (4, 6, 2, 2),
        'cloth': (8, 5, 2, 2), 'rope': (10, 7, 2, 2)}
TEMPLE = {'pillar-pale': (0, 0, 1, 3), 'pillar-broken': (2, 0, 1, 3), 'throne': (1, 12, 2, 3), 'fountain': (11, 12, 3, 3),
          'plaque': (8, 13, 3, 2), 'rubble': (12, 11, 1, 1), 'rubble-2': (13, 11, 1, 1), 'rubble-3': (14, 11, 1, 1)}
STREET = {'lantern': (6, 3, 1, 1), 'fish-rack': (14, 11, 2, 1), 'sword-rack': (14, 13, 2, 1), 'fireplace': (29, 11, 2, 2), 'wood-pile': (32, 17, 1, 2)}
EMOTES = {'dots': 20, 'call': 22, 'ask': 23, 'heart': 27, 'sleep': 28, 'star': 29, 'glad': 6, 'sad': 13, 'cross': 4, 'sly': 9}
# One row of eight after another. The number of a thing is its `cell` in its file.
ITEMS = ['coin', 'letter=Other/Letter', 'late-letter=Other/Letter3', 'answer=Other/Letter2', 'gate-key=Treasure/SilverKey',
         'key=Treasure/GoldKey', 'frog-key=Equipment/Hat/MaskFrog', 'bow=Equipment/Weapon/bow',
         'arrows=Projectile/Arrow', 'sword=Equipment/Weapon/Sword', 'keen-sword=Equipment/Weapon/Sword2', 'riceball=Food/Onigiri',
         'soup=Food/Noodle', 'potion=Potion/LifePot', 'heart-piece=Symbol/Heal', 'mushroom',
         'ore=Resource/GemPurple', 'boots=Equipment/Shoes/BootsWinged', 'vest=Equipment/Armor/ArmorNinjaIron', 'headband=Equipment/Hat/HeadbandRed',
         'clover=Other/Clover', 'ring=Equipment/Ring/RingPearlGold', 'cake', 'fish=Food/Fish',
         'poncho=Equipment/Cloth/PonchoRed', 'hat=Equipment/Hat/HatDouli', 'milk=Potion/MilkPot', 'stamp=Other/Stamp', 'heart=Potion/Heart']
# Drawn here, for the pack has none: a letter is a colour, and a point is nothing.
DRAWN = {'coin': ('''
................
.....kkkkkk.....
...kkyyyyyykk...
..kyyyyyyyygok..
.kyygggggggggok.
.kyggokkkkyggok.
kyygokggggkyggok
kyygokgggokyggok
kyygokgggokyggok
kyygokgoookyggok
.kygkokkkkoygok.
.kyggyyyyyyggok.
..kogggggggook..
...kkooooookk...
.....kkkkkk.....
................'''), 'mushroom': ('''
................
.....kkkkkk.....
...kkrrrrrrkk...
..krrwwrrrrrrk..
.krrrwwrrrwwrrk.
.krrrrrrrrwwrrk.
krrwwrrrrrrrrrrk
krrwwrrrwwrrrrdk
kddrrrrrwwrrdddk
.kkkkkkkkkkkkkk.
....kwwcwwck....
....kwwcwwck....
....kwwwwwck....
....kwwwwcck....
.....kkkkkk.....
................'''), 'cake': ('''
.......y........
......yo........
.......w........
.......w........
....kkkkkkkk....
..kkwwwwwwwwkk..
.kwwrwwwrwwwrwk.
.kwwwwwwwwwwwwk.
.kpwwpwwwpwwppk.
.kppppppppppppk.
.koppoppopppopk.
.koooooooooooodk
.kccccccccccccdk
.koooooooooooodk
..kkddddddddkk..
....kkkkkkkk....''')}
COLOURS = {'k': 0x141b1b, 'r': 0xe0384a, 'd': 0x9c3a55, 'w': 0xf2eaf0, 'c': 0xf0cf98, 'y': 0xffe08a, 'o': 0xd9812e, 'g': 0xf6c343, 'p': 0xffb3b3}


def drawn(name):
    rows = DRAWN[name].strip('\n').split('\n')
    out = Image.new('RGBA', (T, T))
    for y, row in enumerate(rows):
        for x, letter in enumerate(row[:T]):
            if letter != '.':
                c = COLOURS[letter]
                out.putpixel((x, y), (c >> 16, c >> 8 & 255, c & 255, 255))
    return out


def wall(image, x, y):
    """47 tiles out of a frame of five by five: black where all around is wall, and the wall turns to the room."""
    get = lambda u, v: at(image, x + u, y + v)
    ways = {(DOWN, RIGHT): (1, 0), (DOWN, LEFT): (2, 0), (UP, RIGHT): (1, 4), (UP, LEFT): (2, 4)}
    sides = ((DOWN, (3, 0)), (UP, (3, 4)), (RIGHT, (0, 1)), (LEFT, (4, 1)))
    corners = ((DOWN_RIGHT, (0, 0)), (DOWN_LEFT, (4, 0)), (UP_RIGHT, (0, 4)), (UP_LEFT, (4, 4)))
    out = []
    for s in SUMS:
        tile = Image.new('RGBA', (T, T), BLACK + (255,))
        gone = [side for side, _ in sides if not s & side]
        if len(gone) == 4:
            tile = at(image, x + 2.5, y + 1.5)
        elif UP in gone and DOWN in gone:
            tile.paste(get(3, 4).crop((0, 0, T, 8)), (0, 0))
            tile.paste(get(3, 0).crop((0, 8, T, T)), (0, 8))
        elif LEFT in gone and RIGHT in gone:
            tile.paste(get(4, 1).crop((0, 0, 8, T)), (0, 0))
            tile.paste(get(0, 1).crop((8, 0, T, T)), (8, 0))
        elif len(gone) == 2:
            tile.alpha_composite(get(*next(place for pair, place in ways.items() if set(pair) == set(gone))))
        elif gone:
            tile.alpha_composite(get(*dict(sides)[gone[0]]))
        else:
            for corner, place in corners:
                if not s & corner:
                    tile.alpha_composite(get(*place))
                    break
        out.append(tile)
    return out


def rooms(folder, out):
    folder += '/Backgrounds/Tilesets/Interior'
    floor, walls = (Image.open(f'{folder}/{n}.png').convert('RGBA') for n in ('TilesetInteriorFloor', 'TilesetWallSimple'))
    # The holes in the frames are the room. What stands there is the floor below.
    t = Tiles()
    for name, x, y in (('bricks', 0, 0), ('tiles', 0, 6), ('stones', 0, 12), ('parquet', 11, 0), ('mats', 11, 6), ('slate', 11, 12)):
        t.terrain(name, 'blob', blob(floor, x, y))
        t.terrain(name + '-plain', 'one', [at(floor, x + (1 if x < 11 else 1), y + 1)])
    for name, x, y in (('wall-cream', 0, 0), ('wall-red', 5, 0), ('wall-wood', 0, 6), ('wall-green', 5, 6)):
        t.terrain(name, 'blob', wall(walls, x, y), ['solid'])
    t.save(out + '/rooms', '''\
# Rooms from above, in tiles of 16 pixels. Floors that find their edges: `bricks`, `tiles`, `stones`, `parquet`, `mats`, `slate`, each
# also without an edge, as `bricks-plain`. Walls: `wall-cream`, `wall-red`, `wall-wood`, `wall-green`. Draw a ring of wall around the
# floor, one cell thick, and leave a gap for the door.
''', 47)


def strip(sheet, name, picture, wide, pivot, fps, mode='once', count=None):
    count = count or picture.width // wide
    for i in range(count):
        sheet.add(f'{name}-{i}', picture.crop((i * wide, 0, (i + 1) * wide, picture.height)), pivot)
    sheet.clip(name, [f'{name}-{i}' for i in range(count)], fps, mode)


def stuff(folder, out):
    sets = folder + '/Backgrounds/Tilesets'
    read = lambda file: Image.open(f'{folder}/{file}.png').convert('RGBA')
    sheet = Sheet(512)
    for file, table in (('TilesetElement', FURNITURE), ('tileset_bed', BEDS), ('tileset_camp', CAMP), ('TilesetTemple', TEMPLE), ('TilesetHouse', STREET)):
        image = Image.open(f'{sets}/{file}.png').convert('RGBA')
        for name, (x, y, wide, high) in table.items():
            picture = at(image, x, y, wide, high)
            if name == 'curtain':
                picture = at(image, 7, 9, 1, 1)
            box = clear(picture).getchannel('A').getbbox()
            sheet.add(name, picture, ((box[0] + box[2]) // 2, box[3]))
    # A lantern of paper hangs where theirs is of iron.
    post = at(Image.open(f'{sets}/tileset_camp.png').convert('RGBA'), 6, 5, 1, 2)
    post.paste((0, 0, 0, 0), (8, 5, T, 2 * T))
    red = at(Image.open(f'{sets}/TilesetHouse.png').convert('RGBA'), 6, 3, 1, 1)
    lamp = Image.new('RGBA', (20, 2 * T))
    lamp.alpha_composite(post, (0, 0))
    lamp.alpha_composite(red.crop(red.getchannel('A').getbbox()), (8, 5))
    sheet.add('lamp', lamp, (4, 2 * T))
    # The front of the temple: a gable on brick, with four pillars, steps and an open door.
    temple = Image.open(f'{sets}/TilesetTemple.png').convert('RGBA')
    front = Image.new('RGBA', (9 * T, 10 * T))
    for x in (0, 3, 6):
        front.alpha_composite(at(temple, 4, 6, 3, 3), (x * T, 6 * T))
    front.alpha_composite(at(temple, 8, 6, 3, 3), (3 * T, 6 * T))
    for x in (0, 2, 6, 8):
        front.alpha_composite(at(temple, 11, 6, 1, 3), (x * T, 6 * T))
    front.alpha_composite(at(temple, 11, 0, 9, 6), (0, 0))
    for x in (3, 4, 5):
        front.alpha_composite(at(temple, 3, 9 + (x == 4), 1, 1), (x * T, 9 * T))
        front.alpha_composite(at(temple, 3, 10, 1, 1), (x * T, 9 * T))
    sheet.add('temple', front, (72, 144))
    # A gate of planks for a gap of two cells in a palisade: shut, half open, open.
    plank = at(Image.open(f'{sets}/TilesetHouse.png').convert('RGBA'), 26, 19, 1, 1)
    for i, wide in enumerate((T, 9, 4)):
        gate, wing = Image.new('RGBA', (2 * T, T)), plank.resize((wide, T), Image.NEAREST)
        gate.paste(wing, (0, 0))
        gate.paste(ImageOps.mirror(wing), (2 * T - wide, 0))
        sheet.add(f'planks-{i}', gate, (T, T))
    sheet.clip('planks-open', [f'planks-{i}' for i in range(3)], 9, 'once')
    sheet.clip('planks-shut', [f'planks-{i}' for i in (2, 1, 0)], 9, 'once')
    sheet.add('boat', read('Backgrounds/Vehicles/Boat'), (40, 24))
    sheet.add('sail', read('Backgrounds/Vehicles/Sail'), (4, 42))
    sheet.add('net', read('Backgrounds/Vehicles/FishNet'), (16, 24))
    sheet.add('crane', read('Backgrounds/Vehicles/Crane'), (24, 34))
    for name, number in EMOTES.items():
        sheet.add('says-' + name, read(f'Ui/Emote/emote{number}'), (7, 13))
    for name in ('mushroom', 'cake', 'coin'):
        sheet.add(name, drawn(name), (8, 15))
    for name in ('letter=Other/Letter', 'heart=Potion/Heart', 'arrow=Projectile/Arrow', 'key=Treasure/GoldKey'):
        name, file = name.split('=')
        picture = read('Items/' + file)
        sheet.add(name, picture, (picture.width // 2, picture.height // 2))
    strip(sheet, 'leaf', read('FX/Particle/Leaf'), 12, (6, 4), 8, 'loop')
    strip(sheet, 'petal', read('FX/Particle/LeafPink'), 12, (6, 4), 8, 'loop')
    strip(sheet, 'spark', read('FX/Magic/Spark/SpriteSheet'), 30, (15, 17), 18)
    strip(sheet, 'ring', read('FX/Magic/Circle/SpriteSheetWhite'), 32, (16, 16), 18)
    strip(sheet, 'splash', read('FX/Elemental/Water/SpriteSheet'), 44, (22, 27), 14)
    strip(sheet, 'dust', read('FX/Smoke/SmokeCircular/SpriteSheet'), 40, (20, 9), 16)
    strip(sheet, 'burst', read('FX/Elemental/Explosion/SpriteSheet'), 40, (20, 28), 16)
    strip(sheet, 'shards', read('FX/Particle/Vase'), 14, (7, 7), 14)
    strip(sheet, 'bubble', read('FX/Projectile/BigEnergyBall'), read('FX/Projectile/BigEnergyBall').width // 4, (16, 16), 9, 'loop', 4)
    strip(sheet, 'fire', read('FX/Particle/Fire'), 8, (4, 11), 9, 'loop')
    strip(sheet, 'glint', read('FX/Particle/Spark'), 10, (5, 4), 9)
    strip(sheet, 'cut', read('FX/Particle/Grass'), 12, (6, 7), 14)
    sheet.add('cloud', read('FX/Particle/Clouds'), (40, 18))
    # A plate in the floor. With a weight on it, it lies lower and its ring shines.
    for name, high, face, ring in (('plate', 3, (0xa8, 0x98, 0xa8), (0x70, 0x62, 0x7c)), ('plate-down', 1, (0x70, 0x62, 0x7c), (0xff, 0xc2, 0x7a))):
        plate = Image.new('RGBA', (18, 18))
        draw = ImageDraw.Draw(plate)
        draw.rectangle((0, 3 - high, 17, 17), EDGE)
        draw.rectangle((1, 4 - high, 16, 16 - high), face)
        draw.line((1, 4 - high, 16, 4 - high), tuple(v + 28 for v in face))
        draw.ellipse((5, 6 - high, 12, 13 - high), None, ring)
        sheet.add(name, plate, (9, 9))
    sheet.pictures['none'] = Image.new('RGBA', (1, 1), EDGE + (0,))
    for name in ('says-heart', 'says-star', 'says-call', 'says-ask', 'cloud'):
        sheet.clip(name, [name], 1, 'once')
    sheet.save(out + '/stuff', '''\
# Furniture, the front of the temple, boats, small signs over heads (`says-heart`), and things that fly and burst. A sprite shows one by
# its name, as in `sprite = { image = "sprites/stuff.webp", frame = "bed-red", layer = 2, by_y = true }`. The origin of all that stands is the ground.
''')


def foes(folder, out):
    """The monsters of the wood from the side, with the clips that `system/enemy-flat` asks for."""
    os.makedirs(out + '/foes', exist_ok=True)
    for name, theirs in (('mouse', 'Mouse'), ('racoon', 'Racoon'), ('bamboo', 'Bamboo'), ('bat', 'BlueBat'), ('spider', 'SpiderRed')):
        image = Image.open(f'{folder}/Actor/Monster/{theirs}/SpriteSheet.png').convert('RGBA')
        sheet, side, feet = Sheet(128), dict(SIDES)['side'], (8, 16)
        end = town.smoke(folder, sheet, 8)
        steps = [f'step-{i}' for i in range(4)]
        for i in range(4):
            sheet.add(steps[i], at(image, side, i), feet)
        sheet.add('white', flash(at(image, side, 0)), feet)
        sheet.clip('idle', steps, 4)
        sheet.clip('walk', steps, 8)
        sheet.clip('hurt', ['white', steps[1], steps[1]], 12, 'once')
        sheet.clip('die', ['white'] + end, 14, 'once')
        sheet.save(f'{out}/foes/{name}', '# A monster of the wood, one unit high, from the side to the right. Its origin is the ground.\n')


def hero(folder, out):
    """The ninja of the village, with a bow besides."""
    blade = Image.open(f'{folder}/Actor/CharacterAnimated/Weapon/Katana.png').convert('RGBA')
    bow = Image.open(f'{folder}/Items/WeaponCharacter/Bow/Sprite.png').convert('RGBA')
    held = {'down': (bow, (25, 41)), 'up': (ImageOps.flip(bow), (25, 21)), 'side': (bow.rotate(90, expand=True), (41, 27))}
    sheet, frames = Sheet(256), {}
    for part in ('Idle', 'Walk', 'Attack', 'Hit', 'Dead', 'Roll', 'Push', 'Item', 'Pickup', 'Jump'):
        image = Image.open(f'{folder}/Actor/CharacterAnimated/NinjaBlue/Separate/{part}.png').convert('RGBA')
        for x in range(image.width // 32):
            for y in range(image.height // 32):
                frame, feet = at(image, x * 2, y * 2, 2, 2), (16, 25)
                if part == 'Attack':
                    whole, sword = Image.new('RGBA', (64, 64)), at(blade, x * 4, y * 4, 4, 4)
                    for picture, place in ((sword, (0, 0)), (frame, (16, 16)))[::-1 if x != 1 else 1]:
                        whole.alpha_composite(picture, place)
                    side = next((side for side, theirs in SIDES if theirs == x), None)
                    if side and y in (0, 2):
                        shoots = Image.new('RGBA', (64, 64))
                        for picture, place in (held[side], (frame, (16, 16)))[::-1 if x != 1 else 1]:
                            shoots.alpha_composite(picture, place)
                        sheet.add(f'shoots-{side}-{y}', shoots, (32, 41))
                    frame, feet = whole, (32, 41)
                sheet.add(f'{part.lower()}-{x}-{y}', frame, feet)
                frames.setdefault((part, x), []).append(f'{part.lower()}-{x}-{y}')
                if part == 'Hit':
                    sheet.add(f'white-{x}', flash(frame), feet)
    for side, x in SIDES:
        get = lambda part: frames[part, x]
        steps = ', events = { 1 = "footstep", 3 = "footstep" }'
        blow = get('Attack')
        sheet.clip(f'idle-{side}', get('Idle'), 5)
        sheet.clip(f'walk-{side}', get('Walk'), 8, more=steps)
        sheet.clip(f'run-{side}', get('Walk'), 13, more=steps)
        sheet.clip(f'strike-{side}', [blow[0], blow[1], blow[1], blow[2], blow[2], blow[3]], 24, 'once')
        sheet.clip(f'shoot-{side}', [f'shoots-{side}-0'] * 3 + [f'shoots-{side}-2'] * 3, 18, 'once')
        sheet.clip(f'dash-{side}', get('Roll'), 14)
        sheet.clip(f'push-{side}', get('Push'), 7)
        sheet.clip(f'hurt-{side}', [f'white-{x}', get('Hit')[0], get('Hit')[1]], 12, 'once')
        sheet.clip(f'die-{side}', [f'white-{x}', get('Hit')[1], *frames['Dead', 0]], 10, 'once')
    sheet.clip('cheer', [frames['Item', 0][0]] + [frames['Item', 0][1]] * 5, 6, 'once')
    sheet.clip('take', frames['Pickup', 0], 5, 'once')
    sheet.save(out + '/pip', '''\
# The hero, one unit high. For the three sides `-down`, `-up` and `-side`, which is to the right: `idle`, `walk`, `run`, `strike`, `shoot`,
# `dash`, `push`, `hurt`, `die`. For all sides: `cheer`, which holds up what was found, and `take`. The origin is the ground between the feet.
''')


def double(image):
    """Twice as large, with round corners instead of coarse steps: the rule of Scale2x."""
    image = clear(image)
    get, large = image.load(), Image.new('RGBA', (image.width * 2, image.height * 2))
    pixel = lambda x, y: get[min(max(x, 0), image.width - 1), min(max(y, 0), image.height - 1)]
    for y in range(image.height):
        for x in range(image.width):
            here, up, right, down, left = (pixel(x + a, y + b) for a, b in ((0, 0), (0, -1), (1, 0), (0, 1), (-1, 0)))
            corners = [here] * 4
            if left != right and up != down:
                corners = [one if one == two else here for one, two in ((left, up), (up, right), (left, down), (down, right))]
            for i, corner in enumerate(corners):
                large.putpixel((x * 2 + i % 2, y * 2 + i // 2), corner)
    return large


def frog(folder, out):
    sheet, feet = Sheet(512), (40, 67)
    frames = {}
    for name, file in (('idle', 'Idle40x40'), ('call', 'Attack'), ('puff', 'Charge'), ('hurt', 'Hit'), ('leap', 'Jump')):
        image = Image.open(f'{folder}/Actor/Boss/GiantFrog/{file}.png').convert('RGBA')
        for i in range(image.width // 40):
            sheet.add(f'{name}-{i}', double(image.crop((i * 40, 0, i * 40 + 40, 40))), feet)
            frames.setdefault(name, []).append(f'{name}-{i}')
    sheet.clip('idle', frames['idle'], 6)
    sheet.clip('puff', frames['puff'], 12, 'once')
    sheet.clip('call', frames['call'], 12)
    sheet.clip('hurt', frames['hurt'], 12, 'once')
    sheet.clip('crouch', frames['leap'][4:], 10, 'once')
    sheet.clip('leap', frames['leap'][:4], 10, 'once')
    sheet.clip('land', frames['leap'][4:] + frames['leap'][4:5], 12, 'once')
    # Below him, and where he comes down. How strong they are is in the prefabs, for a sheet has no half pixels.
    for name, size, rim in (('shade', (68, 24), 0), ('mark', (72, 32), 2)):
        shade = Image.new('RGBA', size)
        ImageDraw.Draw(shade).ellipse((0, 0, size[0] - 1, size[1] - 1), EDGE, (0xff, 0xc2, 0x7a) if rim else None, rim)
        sheet.add(name, shade, (size[0] // 2, size[1] // 2))
    sheet.save(out + '/broom', '''\
# The great frog, four units wide. `idle`, `puff` (it takes a deep breath), `call`, `crouch`, `leap`, `land`, `hurt`. `shade` lies
# below him, and `mark` where he comes down.
''')


def grandmother(folder, out):
    """The pack has only two steps of her."""
    image, sheet = Image.open(f'{folder}/Actor/Character/OldWoman/SpriteSheet.png').convert('RGBA'), Sheet(128)
    for side, x in SIDES:
        for i in range(2):
            sheet.add(f'step-{side}-{i}', at(image, x, i), (8, 16))
        sheet.add(f'breath-{side}', town.breath(at(image, x, 0), 13), (8, 16))
        for clip, frames, fps in (('idle', [f'step-{side}-0', f'breath-{side}'], 1.3), ('walk', [f'step-{side}-0', f'step-{side}-1'], 5)):
            sheet.clip(f'{clip}-{side}', frames, fps)
    sheet.clip('cheer', ['step-down-0', 'step-down-1'], 5)
    sheet.save(out + '/oda', '# An old woman, one unit high, with `idle` and `walk` for three sides, and `cheer`.\n')


def faces(folder, out):
    os.makedirs(out + '/faces', exist_ok=True)
    for name, file in FACES.items():
        picture = Image.open(f'{folder}/Actor/{file}/Faceset.png').convert('RGBA')
        save(picture.resize((picture.width * 4, picture.height * 4), Image.NEAREST), f'{out}/faces/{name}')


def items(folder, out):
    """Large pixels in cells of 128, as the pages of the bag want them."""
    across, cell = 8, 128
    whole = Image.new('RGBA', (across * cell, (len(ITEMS) + across - 1) // across * cell), EDGE + (0,))
    lines = []
    for i, own in enumerate(ITEMS):
        name, _, file = own.partition('=')
        if file == 'Equipment/Weapon/bow':
            theirs = Image.open(f'{folder}/Items/WeaponCharacter/Bow/Sprite.png').convert('RGBA')
            picture = theirs.rotate(45, resample=Image.NEAREST, expand=True)
        else:
            picture = Image.open(f'{folder}/Items/{file}.png').convert('RGBA') if file else drawn(name)
        picture = clear(picture)
        picture = picture.crop(picture.getchannel('A').getbbox())
        times = max(1, 120 // max(picture.size))
        picture = picture.resize((picture.width * times, picture.height * times), Image.NEAREST)
        x, y = i % across * cell, i // across * cell
        whole.paste(picture, (x + (cell - picture.width) // 2, y + (cell - picture.height) // 2))
        lines.append(f'{name} = [{x}, {y}, {cell}, {cell}]')
    save(whole, out + '/items')
    with open(out + '/items.toml', 'w') as text:
        text.write('# One icon for each file of `assets/items`, by the same name. `cell = [column, row]` there is the place in this picture.\n'
                   'pixels_per_unit = 170\n\n[frames]\n' + '\n'.join(lines) + '\n')


def icon(out):
    """The hero, a letter and the evening at the lake, for the window and the dock."""
    face = Image.open(out + '/faces/pip.webp').convert('RGBA').resize((38, 38), Image.NEAREST)
    letter = Image.open(out + '/items.webp').convert('RGBA').crop((128, 0, 256, 128)).resize((16, 16), Image.NEAREST)
    back, todo, seen = face.getpixel((0, 0)), [(x, 0) for x in range(38)], set()
    while todo:
        x, y = todo.pop()
        if (x, y) in seen or not (0 <= x < 38 and 0 <= y < 31):
            continue
        seen.add((x, y))
        if max(abs(a - b) for a, b in zip(face.getpixel((x, y)), back)) < 7:
            face.putpixel((x, y), (0, 0, 0, 0))
            todo += [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]
    size, corner = 48, 9
    whole = Image.new('RGBA', (size, size))
    draw = ImageDraw.Draw(whole)
    for y, color in ((0, '#3a3470'), (9, '#6b4390'), (17, '#b4527f'), (24, '#ee7a5c'), (30, '#ffb35c'), (35, '#2f5f8c'),
                     (41, '#274a78')):
        draw.rectangle([0, y, size, size], fill=color)
    for star in ((6, 5), (38, 4), (43, 12), (12, 13), (30, 7)):
        draw.point(star, fill='#fff2c0')
    whole.alpha_composite(face, (3, 10))
    whole.alpha_composite(letter, (30, 29))
    for x in range(size):
        for y in range(size):
            near = [min(max(at, corner), size - 1 - corner) for at in (x, y)]
            if (x - near[0]) ** 2 + (y - near[1]) ** 2 > corner ** 2 + 2:
                whole.putpixel((x, y), (0, 0, 0, 0))
    whole.resize((size * 16, size * 16), Image.NEAREST).save(out + '/../icon.png', optimize=True)


if __name__ == '__main__':
    folder, out = sys.argv[1:3]
    os.makedirs(out, exist_ok=True)
    rooms(folder, out)
    stuff(folder, out)
    foes(folder, out)
    hero(folder, out)
    frog(folder, out)
    faces(folder, out)
    items(folder, out)
    town.PEOPLE = {'tilly': 'MaskFrog'}
    town.people(folder, out)
    grandmother(folder, out)
    icon(out)
