"""Doors, chests, coins, food, paper, tools, things that fall and break."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "steps", "art"))
from sounds import *

PIECE = "sound/world"
FOLDER = "sounds/world/"
LOCK = "DOORHdwr"
SHED = "Shed, Open"
LIBRARY = "Little Library"
CORK = "Champagne"


def put(name, sounds, level, peak=-3.0, quality=0.4, drive=0):
    sounds = [squeeze(norm(x), drive) for x in sounds] if drive else sounds
    takes(PIECE, FOLDER + name, sounds, level, peak, quality)


def turns(sound, count, tones=2.0, seed=1):
    """More takes of what was recorded once: another pitch, another balance of low and high."""
    out = []
    for i in range(count):
        dice = Dice(seed * 100 + i)
        x = pitch(sound, tones * ((i + 1) // 2) * (-1) ** i / max(1, count // 2))
        out.append(ends(shelf(x, dice.near(1500, 0.3), dice.between(-2.5, 2.5)) if i else x, 0.0008, 0.03))
    return out


def thump(dice, hz, long):
    t = seconds(long * 6)
    return norm(fall(sweep(t, [(0, hz * 1.7), (0.03, hz), (long * 6, hz * 0.85)]), long) * np.minimum(1, t / 0.0015))


def crumbs(dice, long, hz, count, ring=0.0025):
    """Small things that fall."""
    out = np.zeros(int((long + ring * 6) * RATE))
    for _ in range(count):
        n = int(min(long, abs(dice.own.normal(0, long / 2.2))) * RATE)
        bit_ = rings(seconds(ring * 5), [(dice.near(hz, 0.5), 1, ring), (dice.near(hz * 2.3, 0.4), 0.5, ring * 0.6)])
        out[n : n + len(bit_)] += bit_ * dice.between(0.1, 1) ** 2
    return norm(shape(out, [(0, 1), (long, 0.15), (len(out) / RATE, 0)]))


def bells(dice, notes, gap, long, sharp=1.0):
    out = np.zeros(1)
    for k, n in enumerate(notes):
        hz = 440 * 2 ** ((n - 69) / 12)
        ring = rings(seconds(long * 5), [(hz, 1, long), (hz * 2.003, 0.4 * sharp, long * 0.6), (hz * 3.01, 0.25 * sharp, long * 0.4), (hz * 5.42, 0.14 * sharp, long * 0.14)], dice)
        out = mix(out, (ring, -0.4 * k, gap * k))
    return norm(out)


# ---- Doors

locks = [bit(LOCK, a, b, above=200) for a, b in ((0.0, 0.47), (1.19, 1.6), (3.36, 3.84), (4.36, 5.05), (8.76, 9.27), (10.85, 11.34))]
latch = [bit(p, a, b, above=120) for p, a, b in (("Environment/door_open", 0, 0.4), (LOCK, 9.8, 10.1), ("Household_Door_Wood_Open", 0, 0.6))]
hinge = [bit("Household_Door_Wood_Open", 0.6, 1.01, above=300), bit("foley_creak_1", 0, 0.3, above=200), bit("wood_creak_1", 0.6, 1.4, above=250)]
swing = [bit("wood_scrape_1", 0.25, above=150), bit("wood_scrape_2", 0.2, above=150), bit("Cloth_Coat", 5.4, 6.0, above=120)]
out = [ends(mix((latch[i], -1), (pitch(hinge[i], -2), -11, 0.1), (low(swing[i], 1800), -13, 0.12)), last=0.08) for i in range(3)]
put("door-open", out, -17)
slam = [bit(SHED, 3.27, 3.9, above=45, longest=0.5), bit(r"chequered-extra/door_open\.", 0.25, above=45, longest=0.4), bit("DOORWood-SGS, CU_Close", above=45, longest=0.55)]
out = [ends(mix((slam[i], -1), (locks[i], -9, 0.03), (thump(Dice(i), 92, 0.05), -7)), last=0.1) for i in range(3)]
put("door-close", out, -13.5, drive=1.5)
put("door-locked", [ends(mix((pitch(latch[1], -2 + i), -3), (pitch(slam[0], 5 - i)[: int(0.12 * RATE)], -6, 0.05), (pitch(latch[0][: int(0.2 * RATE)], i - 1), -4, 0.17), (pitch(slam[0], 4 + i)[: int(0.12 * RATE)], -9, 0.21)), last=0.05) for i in range(3)], -16.5)
put("door-unlock", [bit("Environment/lock_unlock", above=200, since=-9), bit("Environment/lock_lock", above=200, since=-14), bit("Environment/lock_quick", above=200)], -18)
creaks = [bit("creaky_door_short", above=250), bit("creaky_door_long", 0.0, 1.5, above=250, longest=1.4), bit("creaky_door_long", 1.8, 3.4, above=250, longest=1.4)]
put("door-creak", [ends(shape(x, [(0, 0), (0.05, 1), (len(x) / RATE, 1)]), 0.004, 0.15) for x in creaks], -20, -6)

heavy = [bit("industrial_door_close", above=38, longest=0.7), bit("Truck_Back_Door_Closing_Exterior_Mono_01", above=38, longest=0.8), bit("Truck_Trunk_Closing_Mono_01", above=38, longest=0.7)]
drag = [bit("stone_push_medium", above=60), bit("stone_push_short", above=60), bit(r"stone_scrape\.", above=60)]
lifts = [bit("industrial_door_open", above=60, longest=0.7), bit("Truck_Back_Door_Opening_Exterior_Mono_01", above=60, longest=0.8), bit("Truck_Trunk_Opening_Mono_01", above=60, longest=0.7)]
put("gate-open", [ends(mix((lifts[i], -2), (pitch(drag[i], -3)[: RATE], -8, 0.12), (pitch(creaks[i], -7)[: int(0.9 * RATE)], -17, 0.15)), last=0.25) for i in range(3)], -14.5)
put("gate-close", [ends(mix((heavy[i], -1), (thump(Dice(10 + i), 58, 0.12), -3), (pitch(heavy[(i + 1) % 3], -4), -8, 0.01)), last=0.2) for i in range(3)], -10.5, -2, drive=1.8)

hiss = [bit("air_burst", above=500), bit("hydraulic_up", 0.1, 0.8, above=400), bit("hydraulic_down", 0.1, 0.8, above=400)]


def servo(dice, long, a, b):
    """The motor of a sliding door."""
    t = seconds(long)
    f = [(0, a), (long * 0.25, b), (long * 0.8, b * 0.97), (long, a * 0.7)]
    x = 0.6 * low(sweep(t, f, "saw"), 1500) + 0.25 * sweep(t, [(p, 2.01 * h) for p, h in f]) + 0.5 * norm(moving(dice.noise(long), [(p, 6 * h) for p, h in f], 0.7))
    return norm(shape(x, [(0, 0), (0.03, 1), (long * 0.8, 0.8), (long, 0)]))


for name, a, b, level in (("slide-open", 190, 330, -15), ("slide-close", 300, 200, -14.5)):
    out = []
    for i in range(3):
        dice = Dice(20 + i + a)
        clack = pitch(heavy[i], 5)[: int(0.25 * RATE)]
        layers = (hiss[i][: int(0.4 * RATE)], -5), (servo(dice, 0.42, a * (1 + 0.04 * i), b * (1 + 0.04 * i)), -7, 0.02), (clack, -3, 0.4), (thump(dice, 120, 0.04), -7, 0.4)
        first = (pitch(locks[i], -4)[: int(0.1 * RATE)], -5)
        out.append(ends(mix(first, *layers), last=0.1))
    put(name, out, level)

# ---- Chests, levers, buttons

lid = [bit("chest_open", above=70), bit(LIBRARY, 0.0, 0.5, above=120), bit(SHED, 0.0, 0.7, above=90)]
put("chest-open", [ends(mix((locks[i + 2][: int(0.2 * RATE)], (-4, 1, -4)[i]), (lid[i], (-1, -5, -1)[i], 0.06), (pitch(hinge[(i + 1) % 3], -3), -11, 0.14)), last=0.1) for i in range(3)], -16)
shut = [bit("Treasure Chest", above=45), bit(LIBRARY, 4.75, 5.3, above=60), bit("wood_on_wood", above=60)]
put("chest-close", [ends(mix((shut[i], -1), (thump(Dice(30 + i), 105, 0.045), -4), (locks[i], -13, 0.03)), last=0.08) for i in range(3)], -13.5, drive=1.6)
clack = [bit("Vehicle_Car_Hand_Brake_Mono_0?%d" % n, above=150, longest=0.4) for n in (1, 2, 3)]
bolt = [bit("Truck_Seat_Belt_Mono_0?%d" % n, above=150, longest=0.3) for n in (1, 2, 3)]
put("lever", [ends(mix((pitch(clack[i], -5), -2), (pitch(heavy[2], 4)[: int(0.2 * RATE)], -3, 0.2), (pitch(bolt[i], -6), -6, 0.2)), last=0.08) for i in range(3)], -15.5)
put("switch", [bit(p, above=250) for p in ("light_switch_on", "light_switch_off", "socket_switch_on", "socket_switch_off")], -18.5, -4)
press = [bit(r"controller_button_press\.", above=150), bit("controller_button_press_2", above=150), bit(r"UI/click_double_off\.", above=150)]
put("button", [ends(mix((pitch(press[i], -5)[: int(0.15 * RATE)], 0), (thump(Dice(40 + i), 150, 0.02), -8)), last=0.04) for i in range(3)], -18)
tick = [bit(p, above=400) for p in ("clock_tick_only", "clock_tock_only")]
put("clock", tick, -21, -6)

# ---- Coins, gems, things

small = [bit("coin_jingle_small", above=900), bit("coins_gather_small", above=900), bit("coins_gather_quick", above=900)]
out = []
for i in range(5):
    dice = Dice(50 + i)
    f = dice.near(4100, 0.1)
    partials = [(f, 1, 0.09), (f * 1.47, 0.8, 0.07), (f * 2.08, 0.5, 0.045), (f * 2.83, 0.35, 0.03)]
    first, second = rings(seconds(0.3), partials, dice), rings(seconds(0.35), partials, dice)
    out.append(ends(mix((norm(first), -4), (norm(second), -1, dice.near(0.055)), (pitch(small[i % 3], dice.between(-3, 1))[: int(0.3 * RATE)], -7)), 0.0005, 0.06))
put("coin", out, -15.5, -4)
put("coins", [bit("coins_gather_medium", above=700), bit("coins_gather_quick", above=700, tones=-1), bit("coins_gather_small", above=700, tones=-2)], -15.5, -4)
out = []
for i in range(3):
    dice = Dice(60 + i)
    notes = ((88, 95), (90, 97), (86, 93))[i]
    out.append(ends(mix((bells(dice, notes, 0.06, 0.18), 0), (bells(dice, [n + 12 for n in notes], 0.06, 0.1), -10, 0.012)), 0.001, 0.2))
put("gem", out, -16, -5)
out = []
for i in range(3):
    dice = Dice(70 + i)
    notes = ((67, 71, 74, 79), (69, 73, 76, 81), (65, 69, 72, 77))[i]
    out.append(ends(mix((bells(dice, notes, 0.05, 0.16, 0.6), 0), (shape(norm(moving(dice.noise(0.45), [(0, 900), (0.45, 5000)], 0.4)), [(0, 0), (0.2, 1), (0.45, 0)]), -14)), 0.001, 0.2))
put("power", out, -13.5, -4)
grabs = [bit("item_equip", above=150), bit("wood_small_pickup", above=150, longest=0.35), bit("weapon_pick_up", 0.3, 0.7, above=150), bit("Cloth_Coat", 5.4, 5.75, above=200), bit("aluminium_can_pick_up", above=200, longest=0.35)]
put("pick-up", [ends(x, last=0.05) for x in grabs], -18, -4)
put("put-down", [ends(mix((bit(p, above=170, longest=0.25), 0), (thump(Dice(75 + i), 140, 0.025), -8)), last=0.05) for i, p in enumerate(("wood_small_drop", "ceramic_jar_close", "bricks_place", "chips_place_2"))], -17, -4)
put("keys", [bit("keys_1", above=700, since=-14), bit("keys_2", above=700, since=-10), bit("keys_jingling", above=700, since=-14)], -18, -5)

# ---- Food, drink, paper

pop = [bit(CORK, a, b, above=120) for a, b in ((0.0, 0.39), (2.1, 2.3), (4.01, 4.4))]
put("cork", [x[: int(0.3 * RATE)] for x in pop], -15, drive=1.4)
gulp = [bit(r"human_gulp\.", above=90), bit("human_gulp_2", above=90)]
put("drink", gulp + [ends(mix((gulp[0], 0), (pitch(gulp[1], 1), -1, 0.42)), last=0.05)], -18, -4)
bite = bit("munching_food", above=110)
put("eat", [ends(bite[int(a * RATE) : int(b * RATE)], 0.003, 0.05) for a, b in ((0, 0.36), (0.4, 0.72), (0.74, 1.1))], -18, -4)
put("page", [bit("Items/page_turn", above=250, since=-16), bit("chequered-extra/page_turn", above=250, since=-16), bit("paper_move", above=250, since=-16)], -20, -6)
put("map-open", [bit("map_open", above=200), bit("map_close", above=200, tones=1)], -19, -5)
put("book-open", [bit("book_open", above=80, since=-14)], -19, -5)
put("book-close", turns(bit("book_close", above=70, since=-14), 2), -16, -4)

# ---- Things that fall, break and are moved

out = []
for i, p in enumerate((r"hit_muffled\.", "hit_muffled_2", r"impact_heavy_dull\.", "impact_heavy_dull_2", "drop_muffled")):
    dice = Dice(80 + i)
    out.append(ends(mix((bit(p, above=45, longest=0.35), 0), (thump(dice, 82, 0.05), -4)), last=0.08))
put("thud", out, -11, drive=1.7)
boards = [bit("Board Drop 0%d" % n, above=80, longest=0.24) for n in (1, 2, 3, 4, 5)]
put("thud-wood", [ends(mix((x, 0), (thump(Dice(90 + i), 125, 0.035), -5)), last=0.08) for i, x in enumerate(boards)], -12, drive=1.7)
clang = bit("metal_clang", above=120)
pans = [pitch(clang, -4), pitch(clang, 1), bit("ammo|clattering_around", above=150, longest=0.6), pitch(bit("weapon_drop", above=120, since=-14, longest=0.6), -2)]
put("thud-metal", [ends(mix((fall(x, 0.16), 0), (thump(Dice(100 + i), 110, 0.05), -4)), last=0.12) for i, x in enumerate(pans)], -12, drive=1.5)
rocks = [bit(p, above=140, longest=0.2) for p in ("brick_on_brick", "stone_on_stone", "wood_on_stone", "bricks_drop")]
put("thud-stone", [ends(mix((pitch(x, -3), 0), (thump(Dice(110 + i), 95, 0.04), -4)), last=0.08) for i, x in enumerate(rocks)], -12, drive=1.7)

split = bit("wooden_door_break", above=60, since=-10)
snapping = [bit("baseball_bat_on_wood", above=90), bit("bone_snap", above=90), bit("bamboo_drop", above=90, longest=0.35), bit("wood_gather", above=90, longest=0.5)]
out = []
for i in range(4):
    dice = Dice(120 + i)
    layers = (pitch(split, (0, -2, 2, -3)[i])[: int(0.7 * RATE)], 0), (pitch(snapping[i], -2), -2), (thump(dice, 105, 0.05), -5)
    out.append(ends(mix(*layers, (pitch(boards[i], 3), -9, dice.near(0.13)), (pitch(boards[(i + 2) % 5], 5), -13, dice.near(0.27)), (crumbs(dice, 0.5, 1300, 45), -13, 0.05)), 0.0005, 0.12))
put("crate-break", out, -9.5, -2.5, drive=1.8)
shards = [bit("western-fps-2d/sounds/glass-breaking-%d" % n, above=200) for n in (1, 2)] + [bit("window-hit-%d" % n, above=200) for n in (1, 2)]
pots = [bit(p, above=150) for p in ("pottery_clang", "ceramic_jar_close", "ceramic_jar_open")]


def tinkle(dice, long, hz, count, ring):
    return crumbs(dice, long, hz, count, ring)


out = []
for i in range(3):
    dice = Dice(130 + i)
    layers = (pitch(rocks[i], 6)[: int(0.12 * RATE)], -2), (pitch(pots[i], -2 + i)[: int(0.3 * RATE)], -4), (tinkle(dice, 0.35, 1900, 34, 0.007), -3, 0.012), (thump(dice, 170, 0.025), -7)
    out.append(ends(mix(*layers), 0.0005, 0.08))
put("pot-break", out, -12, drive=1.5)
out = []
for i in range(4):
    dice = Dice(140 + i)
    layers = (ends(shards[i][: int(0.8 * RATE)], 0.0008), 0), (tinkle(dice, 0.6, 5200, 45, 0.012), -8, 0.02), (ends(norm(high(dice.noise(0.04), 3000) * np.exp(-seconds(0.04) / 0.008)), 0.0005), -5)
    out.append(ends(mix(*layers), 0.002, 0.12))
put("glass-break", out, -11.5, drive=1.3)
put("stone-push", [ends(bit(p, above=50, since=-14), 0.03, 0.15) for p in ("stone_push_short", "stone_push_medium", "stone_push_long")], -15)
put("wood-push", [ends(mix((bit(p, a, above=80, longest=1), 0)), 0.02, 0.1) for p, a in (("wood_scrape_1", 0.28), ("cardboard_push", 0), ("wood_scrape_2", 0.22))], -17)
rumble = bit("stone_rumble", above=32)
long_ = [ends(mix((pitch(rumble, -3), 0), (pitch(rumble, -5), -2, 0.5), (crumbs(Dice(150), 1.2, 700, 70, 0.006), -12, 0.1), (pitch(rocks[3], -5), -8, 0.75)), 0.02, 0.4)]
put("rumble", long_, -10, -2.5, drive=1.5)

out = []
plunge = [bit("splash_quick", above=70), bit("impact_wet_big", above=70, longest=0.5), bit("water_splashing", 0.4, 1.0, above=90), bit("plop_quick", above=70)]
for i in range(4):
    dice = Dice(160 + i)
    t = seconds(0.7)
    spray = norm(moving(dice.noise(0.7), [(0, 900), (0.05, dice.near(3400)), (0.7, 1400)], 0.8) * np.exp(-t / 0.13))
    drops = np.zeros(len(t))
    for _ in range(14):
        n = int(dice.between(0.08, 0.55) * RATE)
        d = seconds(0.03)
        f = dice.between(700, 2400)
        drop = fall(sweep(d, [(0, f), (0.03, f * 1.7)]), 0.008) * np.minimum(1, d / 0.001)
        drops[n : n + len(d)] += drop * dice.between(0.2, 1)
    out.append(ends(mix((plunge[i], -2), (spray, -2), (norm(drops), -13), (thump(dice, 130, 0.05), -5)), 0.001, 0.15))
put("splash", out, -13, drive=1.4)

# ---- Work

wet = [bit("baseball_bat_on_wood", above=70), bit("wood_small_hollow", above=70), bit(r"extra/wood\.", above=70), bit("wood_2", above=70)]
split_ = [bit("bone_snap", above=300, longest=0.12), bit("leaves_chop", above=300, longest=0.2)]
out = [ends(mix((pitch(wet[i], -4)[: int(0.2 * RATE)], 0), (pitch(split_[i % 2], i), -7), (thump(Dice(170 + i), 118, 0.035), -3), (crumbs(Dice(174 + i), 0.2, 1600, 14), -18, 0.05)), 0.0005, 0.06) for i in range(4)]
put("chop", out, -12, drive=1.8)
dig = [bit("shovel_dig", 0, 0.36, above=90), bit("land_in_dirt", above=90, longest=0.3), bit("land_in_sand", above=90, longest=0.3), bit("bricks_crunchy", above=120, longest=0.3)]
scoop = [bit(p, above=300, longest=0.35) for p in ("grass_shuffle", "leaf_scrunch_1", "sweep_quick_2", "sweep_quick_3")]
put("dig", [ends(mix((pitch(dig[i], -2), 0), (scoop[i], -8, 0.1), (thump(Dice(180 + i), 90, 0.03), -7)), last=0.08) for i in range(4)], -14.5, drive=1.3)
out = []
for i in range(4):
    dice = Dice(190 + i)
    f = dice.near(2350, 0.06)
    ping = norm(rings(seconds(0.4), [(f, 1, 0.05), (f * 1.58, 0.7, 0.04), (f * 2.4, 0.6, 0.03), (f * 3.3, 0.4, 0.016)], dice))
    out.append(ends(mix((pitch(rocks[i], 2)[: int(0.15 * RATE)], 0), (ping, -8), (thump(dice, 140, 0.02), -6), (crumbs(dice, 0.35, 2300, 30), -13, 0.05)), 0.0005, 0.08))
put("mine", out, -12.5, drive=1.6)
out = []
for i in range(4):
    dice = Dice(200 + i)
    f = dice.near(1180, 0.05)
    ping = norm(rings(seconds(0.3), [(f, 0.6, 0.05), (f * 2.31, 1, 0.04), (f * 3.9, 0.8, 0.03), (f * 5.6, 0.5, 0.018)], dice))
    out.append(ends(mix((pitch(wet[i], 3)[: int(0.1 * RATE)], 0), (ping, -9), (thump(dice, 160, 0.02), -6)), 0.0005, 0.08))
put("hammer", out, -13, drive=1.6)
out = []
for i in range(4):
    dice = Dice(210 + i)
    long = 0.34
    t = seconds(long)
    # Teeth that catch, faster in the middle of the stroke; forwards higher than back.
    teeth = np.cumsum(np.interp(t, [0, long / 2, long], [70, 210, 90])) / RATE
    catch = np.exp(-((teeth % 1) / 0.35))
    body = norm(moving(dice.noise(long), [(0, 1500), (long / 2, dice.near(2900)), (long, 1700)], 0.8))
    wood = norm(band(dice.noise(long), 300, 900))
    out.append(ends(shape(mix((body * catch, 0), (wood * catch, -5)), [(0, 0), (0.04, 1), (long * 0.7, 0.8), (long, 0)]) * (1 if i % 2 else 0.9), 0.004, 0.05))
put("saw", [pitch(x, -2 if i % 2 else 1) for i, x in enumerate(out)], -16, -4)

# ---- Games on a table

rolls = [find(r"dice/.*/Roll %s" % n)[0] for n in ("1d6", "2d6", "1d8", "1d20", "1d12", "2d10")]
put("dice", [trim(high(load(f), 120), -14, -40, 0.002, 0.08, 0.9) for f in rolls], -18, -4)
put("dice-shake", [bit("dice_shake_%d" % n, above=150, longest=0.8) for n in (2, 3, 4)], -19, -4)
put("card", [bit("card_draw_%d" % n, above=250) for n in (1, 2, 3)], -20, -5)
put("cards", [bit(r"card_fan\.", above=250), bit("card_fan_2", above=250)], -20, -5)
put("chip", [bit("chips_place_%d" % n, above=250) for n in (1, 2, 3)], -18.5, -4)
put("chips", [bit(p, above=250) for p in (r"chips_stack\.", "chips_drop", "chips_gather_2")], -18, -4)
put("piece", [ends(mix((bit(p, above=150, longest=0.12), 0), (thump(Dice(220 + i), 210, 0.012), -8)), last=0.03) for i, p in enumerate(("wood_small_hollow", "Materials/wood_small_drop", "metal_blunt_tap"))], -18.5, -4)

report()
