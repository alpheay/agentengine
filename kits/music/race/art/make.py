"""Music for a race, in three layers."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "sound", "steps", "art"))
from sounds import *

PIECE = "music/race"

down, wind, fast_ = (song("Slipstream " + n) for n in ("DOWNSHIFT", "WINDBLOWN", "FAST LANE"))
layer(PIECE, "race-low", down, -15.5)
layer(PIECE, "race-middle", wind, -14.5)
layer(PIECE, "race-high", fast_, -14)
stings(PIECE, "race", fast_, "synth_bass")

report()
