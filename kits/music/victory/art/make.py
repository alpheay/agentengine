"""Music for the screen after a fight that was won."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "sound", "steps", "art"))
from sounds import *

PIECE = "music/victory"

x = song("battle_ceases_loopable")
layer(PIECE, "victory", x, -15.5)
sting(PIECE, "victory-won", "Musical Effects/brass_level_complete", x)

report()
