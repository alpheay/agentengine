"""What each animal is made of. Lengths are in the units of the artist, before `scale` turns them into metres.

`roles` gives the surfaces of the artist to materials of the game, whose colors a prefab can change: a name, or a
function of the middle of a triangle."""
import math


def patches(at):
    """Large soft-edged spots, always at the same places."""
    x, y, z = at
    if z < -3.4:
        return x < 0 and y > 3.45 and z > -4.75
    wave = math.sin(1.9 * z + 0.8 + 1.3 * math.sin(1.7 * y + 0.4 * z)) + 0.9 * math.sin(2.3 * y - 1.1 * z + 1.9 * math.copysign(1, x + 0.05))
    return wave + (0.35 if x > 0 else -0.05) > 0.55


def forelock(role, at):
    """The hair between the ears lies on the forehead and ends in a tip. The artist has it straight ahead like a cap."""
    if role == "hair" and at[2] < -2.8:
        return (at[0] * 0.35, at[1] - 0.18, at[2] - 0.13)
    return at


def low(role, height, other):
    """One role below a height and another one above."""
    return lambda at: role if at[1] < height else other


DARK_EYE = {"color": "#ffffff", "rough": 0.12}
NOSE = {"color": "#2a2224", "rough": 0.4}
HOOF = {"color": "#4b3a35", "rough": 0.5}
DOG = {
    "legs": 1.35, "paws": 1.25, "tail": 1.25, "neck": 1.08,
    "walk": 2.4, "trot": {"speed": 5.5, "length": 0.5}, "gallop": {"speed": 15.0, "travel": 1.7},
    "jump": (0.43, 0.70, 0.84), "land": 0.90, "sit": {},
}
HOOFED = {
    "legs": 1.28, "paws": 1.3, "neck": 1.05, "tail": 1.15, "bend": 26,
    "walk": 2.45, "trot": {"speed": 7.2, "length": 0.60, "lift": 0.55, "bob": 0.09, "duty": 0.44},
    "gallop": {"speed": 16.0, "travel": 2.1}, "jump": (0.47, 0.80, 1.05), "land": 1.15,
    "turning": {"length": 1.0, "rate": 80.0, "lift": 0.3}, "call": {"up": 16, "seconds": 1.6},
}

ANIMALS = {
    "fox": {
        **DOG, "file": "Fox.gltf", "scale": 0.2, "drop": 0.22, "head": 1.38, "ears": 1.15,
        "roles": {"Main": "fur", "Main_Light": "light", "Black": "nose", "Eyes": "eyes", "Grey": "socks"},
        "eye": {"size": 0.1, "tall": 1.3, "deep": 0.5},
        "colors": {"fur": {"color": "#e8792f"}, "light": {"color": "#fff1df"}, "socks": {"color": "#4a3436"},
                   "nose": NOSE, "eyes": DARK_EYE},
        "call": {"up": 38, "seconds": 1.4},
    },
    "wolf": {
        **DOG, "file": "Wolf.gltf", "scale": 0.33, "drop": 0.12, "head": 1.28, "ears": 1.05, "legs": 1.4, "tail": 1.45,
        "neck": 1.25,
        "roles": {"Main": "fur", "Main_Light": "light", "Nose": "nose", "Eyes_Black": "eyes"},
        "eye": {"size": 0.085, "tall": 1.0, "deep": 0.5, "iris": (0.95, 0.62, 0.12)},
        "colors": {"fur": {"color": "#727c8c"}, "light": {"color": "#dfe3ea"}, "nose": NOSE, "eyes": DARK_EYE},
        "call": {"name": "howl", "up": 62, "seconds": 3.0},
    },
    "husky": {
        **DOG, "file": "Husky.gltf", "scale": 0.3, "drop": 0.1, "head": 1.3, "ears": 1.0, "legs": 1.35, "tail": 1.35,
        "roles": {"Material": "fur", "Material.001": "light", "Material.002": "eyes", "Material.003": "eyes",
                  "Material.006": lambda at: "nose" if abs(at[0]) < 0.12 else "eyes"},
        "eye": {"size": 0.085, "tall": 1.15, "deep": 0.5, "iris": (0.25, 0.55, 0.85)},
        "colors": {"fur": {"color": "#4d5564"}, "light": {"color": "#f6f1ea"}, "nose": NOSE, "eyes": DARK_EYE},
        "call": {"up": 30, "seconds": 0.8},
    },
    "horse": {
        **HOOFED, "file": "Horse.gltf", "scale": 0.45, "drop": 0.2, "head": 1.22, "ears": 1.1, "tail": 1.3,
        "roles": {"Main": low("socks", 0.62, "fur"), "Main_Dark": "blaze", "Main_Light": "fur", "Hooves": "hooves",
                  "Hair": "hair", "Muzzle": "muzzle", "Eye_White": "eyes", "Eye_Black": "eyes"},
        "move": forelock,
        "eye": {"size": 0.095, "tall": 1.25, "deep": 0.5},
        "colors": {"fur": {"color": "#a9622f"}, "blaze": {"color": "#fbefdc"}, "socks": {"color": "#f3e5d0"},
                   "hair": {"color": "#43302d"}, "muzzle": {"color": "#7b4c37"}, "hooves": HOOF, "eyes": DARK_EYE},
        "call": {"up": 20, "seconds": 1.5, "shake": 2.5},
    },
    "stag": {
        **HOOFED, "file": "Stag.gltf", "scale": 0.45, "drop": 0.25, "head": 1.22,
        "roles": {"Material": "fur", "Material.001": lambda at: "hooves" if at[1] < 1 else "nose",
                  "Material.003": "light", "Material.010": "dark", "Material.011": "eyes", "Stag_Horns": "antlers"},
        "eye": {"size": 0.09, "tall": 1.25, "deep": 0.5},
        "colors": {"fur": {"color": "#b06a38"}, "light": {"color": "#f3dcb8"}, "dark": {"color": "#7a4a2c"},
                   "antlers": {"color": "#c9a877"}, "nose": NOSE, "hooves": HOOF, "eyes": DARK_EYE},
        "walk": 2.7, "trot": {"speed": 7.6, "length": 0.55, "lift": 0.6, "bob": 0.1, "duty": 0.42},
        "gallop": {"speed": 17.0, "travel": 2.0}, "jump": (0.44, 0.76, 1.0), "land": 1.03, "eats": 6.0,
        "call": {"up": 34, "seconds": 2.4, "ears": 0},
    },
    "deer": {
        **HOOFED, "file": "Deer.gltf", "scale": 0.38, "drop": 0.2, "head": 1.25, "ears": 1.1,
        "roles": {"Main": "fur", "Main_Light": "light", "Main_Dark": "dark", "Eye_Lighter": "light",
                  "Hooves": lambda at: "hooves" if at[1] < 1 else "nose", "Eye_Black": "eyes", "Eye_White": "eyes"},
        "eye": {"size": 0.1, "tall": 1.25, "deep": 0.5},
        "colors": {"fur": {"color": "#c67a42"}, "light": {"color": "#fbe6c8"}, "dark": {"color": "#8d5533"},
                   "nose": NOSE, "hooves": HOOF, "eyes": DARK_EYE},
        "walk": 2.7, "trot": {"speed": 7.6, "length": 0.55, "lift": 0.6, "bob": 0.1, "duty": 0.42},
        "gallop": {"speed": 17.0, "travel": 2.0}, "jump": (0.44, 0.76, 1.0), "land": 1.03,
    },
    "cow": {
        **HOOFED, "file": "Cow.gltf", "scale": 0.34, "drop": 0.2, "head": 1.2, "legs": 1.2,
        "roles": {"Main": lambda at: "patches" if patches(at) else "fur", "Main_Light": "fur", "Muzzle": "muzzle",
                  "Hooves": "hooves", "Horns": "horns", "Eye_Black": "eyes", "Eye_White": "eyes"},
        "eye": {"size": 0.12, "tall": 1.25, "deep": 0.5},
        "colors": {"fur": {"color": "#f8efe2"}, "patches": {"color": "#3f3536"}, "muzzle": {"color": "#eda594"},
                   "horns": {"color": "#e6d3a6"}, "hooves": HOOF, "eyes": DARK_EYE},
        "trot": {"speed": 5.6, "length": 0.72, "lift": 0.45, "bob": 0.07, "duty": 0.5}, "gallop": {"speed": 14.0, "travel": 2.1},
        "call": {"up": 14, "seconds": 2.0},
    },
}
