# Counts ClearType colour-fringe pixels in a region of an on-screen capture (0 = grayscale AA, hundreds = ClearType).
# Usage: python tools/verify/cleartype-check.py capture.png x0 y0 x1 y1
# Capture with: powershell -File tools/verify/screengrab.ps1 -Out capture.png   (PrintWindow/RTB captures do not show ClearType)
import sys
from PIL import Image

path, box = sys.argv[1], tuple(int(v) for v in sys.argv[2:6])
px = Image.open(path).convert("RGB").crop(box).load()
w, h = box[2] - box[0], box[3] - box[1]
n = sum(1 for x in range(w) for y in range(h)
        if max(px[x, y]) - min(px[x, y]) > 30 and 60 < sum(px[x, y]) < 650)
print(n)
