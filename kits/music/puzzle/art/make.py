"""Music to think with, in three layers."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "sound", "steps", "art"))
from sounds import *

PIECE = "music/puzzle"

chords, boops, pause = (song("Hypnotize Me " + n) for n in ("CHORDS", "BOOPS", "BREAK"))
layer(PIECE, "puzzle-chords", chords, -17)
layer(PIECE, "puzzle-pause", pause, -16.5)
layer(PIECE, "puzzle-tones", boops, -16)
stings(PIECE, "puzzle", chords, "xylophone")

report()
