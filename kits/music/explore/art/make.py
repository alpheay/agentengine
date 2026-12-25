"""Music for a wide and friendly world, in three layers."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "sound", "steps", "art"))
from sounds import *

PIECE = "music/explore"

base, jangles, melody = (song("Primordial Soup " + n) for n in ("BASE", "JANGLES", "MELODY"))
layer(PIECE, "explore-calm", base, -17)
layer(PIECE, "explore-more", jangles, -16)
layer(PIECE, "explore-full", melody, -15)
stings(PIECE, "explore", melody, "vibraphone")

report()
