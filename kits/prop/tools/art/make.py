"""Makes the raw fishing rod and its float. `make.sh` calls it: `make.py FOLDER`."""
import math
import sys

import shapes
from shapes import TAU, Shape

out = sys.argv[1]
CORK, WOOD, DARK, STEEL, LINE = "#c99a62", "#8a5533", "#4a3226", "#8a949c", "#eef2f4"

rod = Shape()
rod.lathe([[0, -0.2], [0.02, -0.2], [0.028, -0.185], [0.028, -0.16], [0.022, -0.15]], DARK, 8, 40)
rod.lathe([[0.022, -0.15], [0.026, -0.06], [0.023, 0.03], [0.026, 0.1], [0.02, 0.13]], CORK, 8, 60)
rod.lathe([[0.02, 0.13], [0.024, 0.135], [0.024, 0.25], [0.02, 0.265]], DARK, 8, 40)


def bend(y):
    """The thin end gives way a little."""
    return 0.05 * max(0, (y - 0.4) / 1.15) ** 2


heights = [0.26, 0.6, 0.95, 1.25, 1.55]
rod.tube([(0, y, bend(y)) for y in heights], [0.02, 0.0175, 0.0145, 0.011, 0.007], WOOD, 6)
# The line runs from the reel through the rings, on the side that looks down when somebody holds the rod out.
rings = [0.5, 0.8, 1.07, 1.32, 1.54]
way = [(0, 0.2, 0.075)]
for i, y in enumerate(rings):
    size = 0.024 - 0.003 * i
    z = bend(y) + 0.02 - 0.002 * i + size
    way.append((0, y, z))
    circle = [(size * math.sin(TAU * k / 7), y, z + size * math.cos(TAU * k / 7)) for k in range(7)]
    rod.tube(circle, 0.005, STEEL, 4, True)
rod.tube(way, 0.003, LINE, 3)
# The reel: a foot, a spool with line, and a crank on its left.
reel = Shape().lathe([[0, -0.03], [0.042, -0.03], [0.045, -0.024], [0.045, -0.018], [0.026, -0.016]], STEEL, 10, 40)
reel.lathe([[0.026, -0.016], [0.032, 0], [0.026, 0.016]], LINE, 10, 60)
reel.lathe([[0.026, 0.016], [0.045, 0.018], [0.045, 0.024], [0.042, 0.03], [0, 0.03]], STEEL, 10, 40)
rod.add(reel, (0, 0.2, 0.07), (0, 0, 90)).box((0.014, 0.07, 0.03), DARK, (0, 0.2, 0.03))
rod.tube([(-0.03, 0.2, 0.07), (-0.05, 0.2, 0.07), (-0.052, 0.17, 0.1)], 0.006, STEEL, 5)
rod.tube([(-0.052, 0.17, 0.1), (-0.085, 0.17, 0.1)], 0.011, DARK, 6)
shapes.save(f"{out}/fishing-rod.glb", rod)

float_ = Shape().lathe([[0, -0.1], [0.008, -0.095], [0.01, -0.055]], DARK, 6, 60)
float_.lathe([[0.01, -0.055], [0.04, -0.035], [0.052, 0]], "#f4f2ec", 10,
    60).lathe([[0.052, 0], [0.04, 0.035], [0.012, 0.055]], "#e0392f", 10, 60)
float_.lathe([[0.012, 0.055], [0.008, 0.06], [0.007, 0.13], [0, 0.132]], "#e0392f", 6, 60)
shapes.save(f"{out}/float.glb", float_)
