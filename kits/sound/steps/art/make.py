"""Steps, jumps and landings on 13 kinds of ground."""
from sounds import *

PIECE = "sound/steps"
NOX = "Footsteps_Essentials_NOX_SOUND.*"

# Name, folder and loudness of a step. Soft ground is quieter, as it is outside.
GROUNDS = [
    ("stone", "Footsteps_Rock_", -17.5),
    ("tile", "Footsteps_Tile_", -17.5),
    ("wood", "Footsteps_Wood_", -17),
    ("metal", "Footsteps_MetalV1_", -17),
    ("dirt", "Footsteps_DirtyGround_", -18.5),
    ("gravel", "Footsteps_Gravel_", -17.5),
    ("sand", "Footsteps_Sand_", -19.5),
    ("snow", "Footsteps_Snow_", -18.5),
    ("mud", "Footsteps_Mud_", -18.5),
    ("leaves", "Footsteps_Leaves_", -18),
    ("water", "Footsteps_WaterV1_", -17.5),
    ("grass", "Footsteps_", -19.5),
]


def clean(files, longest):
    """What a foot does, without the rumble of the place."""
    return [trim(high(load(f), 45), -21, -48, 0.002, 0.05, longest) for f in files]


def write_all(name, files, count, level, longest=0.6, peak=-5):
    takes(PIECE, name, alike(clean(files, longest), count), level, peak, 0.35)


for name, folder, level in GROUNDS:
    place = f"steps/{name}/"
    walk = {"grass": NOX + r"Walk_Grass_Mono_\d+"}.get(name, NOX + folder + r"Walk_\d+")
    write_all(f"sounds/{place}step-{name}", find(walk), 6, level)
    land = {
        "grass": NOX + r"Grass_Jump_Land_\d+",
        "gravel": NOX + r"Gravel_Jump/Footsteps_Jump_Land_\d+",
        "water": NOX + r"Water_Jump_Light_\d+",
    }.get(name, NOX + folder + r"Jump_Land_\d+")
    write_all(f"sounds/{place}land-{name}", find(land), 3, level + 4, 0.8, -3)
    off = {
        "grass": NOX + r"Grass_Jump_Start_\d+",
        "gravel": NOX + r"Gravel_Jump/Footsteps_Jump_Start_\d+",
        # Nobody has recorded these two. A quick step is the same movement.
        "mud": NOX + r"Mud_Run_\d+",
        "water": NOX + r"Water_Run_\d+",
    }.get(name, NOX + folder + r"Jump_Start_\d+")
    write_all(f"sounds/{place}jump-{name}", find(off), 2, level - 1, 0.5)

# Carpet, by somebody else. A landing is a step with the thump of a body in it.
carpet = clean(find(r"foley_footstep_carpet_\d"), 0.5)
takes(PIECE, "sounds/steps/carpet/step-carpet", carpet, -21, -5, 0.35)
thump = [low(load(r"Boxing Glove", a, b), 260) for a, b in ((1.19, 1.5), (46.07, 46.4), (0.13, 0.5))]
heavy = [trim(mix(shelf(pitch(c, -3), 1500, -3), (norm(t, -4), 0, 0.004)), -21, -45) for c, t in zip(carpet, thump)]
takes(PIECE, "sounds/steps/carpet/land-carpet", heavy, -17, -3, 0.35)
takes(PIECE, "sounds/steps/carpet/jump-carpet", [pitch(c, 1.5) for c in carpet[2:]], -22, -5, 0.35)

# For ground that says nothing about itself: hard shoes on a floor.
floor = [high(load(f), 45) for f in find(r"foley_footstep_concrete_\d")]
floor = [trim(x, -21, -45, 0.002, 0.04, 0.45) for x in floor]
takes(PIECE, "sounds/steps/plain/step", floor, -18, -5, 0.35)
rock = alike(clean(find(NOX + r"Rock_Jump_Land_\d+"), 0.7), 5)
takes(PIECE, "sounds/steps/plain/land", [shelf(x, 3000, -4) for x in rock[3:]] , -14, -3, 0.35)
takes(PIECE, "sounds/steps/plain/jump", clean(find(NOX + r"DirtyGround_Jump_Start_\d+")[2:] + find(NOX + r"Rock_Jump_Start_\d+")[5:], 0.5), -18.5, -5, 0.35)

report()
