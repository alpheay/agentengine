"""Music for a fight, in three layers, and a darker one with three stages."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "sound", "steps", "art"))
from sounds import *

PIECE = "music/fight"

# Two of them are a quarter as long as the third.
steady, aim, fire = (song("Never Miss " + n) for n in ("STEADY", "TAKE AIM", "FIRE"))
steady, aim = (np.tile(x, (len(fire) // len(x), 1)) for x in (steady, aim))
layer(PIECE, "fight-steady", steady, -16)
layer(PIECE, "fight-aim", aim, -15)
layer(PIECE, "fight-fire", fire, -14)
stings(PIECE, "fight", fire, "brass")
for i, level in enumerate((-16, -15, -14)):
    layer(PIECE, "fight-dark-" + "abc"[i], song(r"Cloak of Darkness STAGE %d\." % (i + 1)), level)

report()
