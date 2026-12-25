"""Music for places that nobody should enter, and for what lives there."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "sound", "steps", "art"))
from sounds import *

PIECE = "music/horror"

x = song("Ludum Dare 32 05")
layer(PIECE, "horror", x, -17)
stings(PIECE, "horror", x, "music_box")
sting(PIECE, "horror-shock", "horror_sting", x, -9.5)
layer(PIECE, "horror-hunt", song("Ludum Dare 38 07"), -14.5)

report()
