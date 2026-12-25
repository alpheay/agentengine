"""Music for menus."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "sound", "steps", "art"))
from sounds import *

PIECE = "music/menu"

x = song("Birdecorator Menu_LOOP")
layer(PIECE, "menu", x, -16.5)
stings(PIECE, "menu", x, "grand_piano")

report()
