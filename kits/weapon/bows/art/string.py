"""Half the string of a bow: 1 metre to the front, for `spans` to stretch. python3 string.py OUT.glb"""
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parents[3] / "prop/treasure/art"))
from shapes import Shape, save  # noqa: E402

shape = Shape()
shape.tube([(0, 0, 0), (0, 0, -1)], 0.0055, "e3d6bd", sides=5)
save(sys.argv[1], shape, plain=True)
