"""Music for running and jumping: a long piece, and a short one in four layers."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "sound", "steps", "art"))
from sounds import *

PIECE = "music/platformer"

x = song("Penguins vs Rabbits")
layer(PIECE, "platformer", x, -14.5)
stings(PIECE, "platformer", x, "8_bit")
for name, file, level in (("groove", "GROOVE", -17), ("melody", r"MELODY\.", -16), ("second", "MELODY 2", -16), ("fast", "ZOOMIES", -15)):
    layer(PIECE, "cheeky-" + name, song("Mischief " + file), level)

report()
