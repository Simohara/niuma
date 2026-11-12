"""Writes niuma/assets/app.ico, the executable's icon, from design/app-icon.png.

    python tools/make-icon.py        (needs Pillow: pip install pillow)

Every size is a PNG cut to a coarse 256-colour palette: the icon is flat colour and looks the same.
"""
import io
import pathlib
import struct

from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent.parent
# 16 to 48 cover the notification area, lists and the task manager at 100 to 300 % scale; 256 the large views
# (Windows scales it down for the sizes in between).
SIZES = [16, 20, 24, 32, 40, 48, 64, 256]

master = Image.open(ROOT / "design/app-icon.png").convert("RGBA")
images = []
for size in SIZES:
    png = io.BytesIO()
    coarse = master.resize((size, size), Image.LANCZOS).quantize(256, method=Image.Quantize.FASTOCTREE)
    # Only the colours that came out: the small sizes use a few dozen, and a full palette outweighs their pixels.
    coarse.remap_palette(sorted(index for _, index in coarse.getcolors())).save(png, "PNG", optimize=True)
    images.append(png.getvalue())

# ICONDIR, then one ICONDIRENTRY per image (a width or height of 0 means 256), then the PNG files.
ico = struct.pack("<HHH", 0, 1, len(SIZES))
offset = len(ico) + 16 * len(SIZES)
for size, png in zip(SIZES, images):
    ico += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(png), offset)
    offset += len(png)
out = ROOT / "niuma/assets/app.ico"
out.write_bytes(ico + b"".join(images))
print("app.ico:", out.stat().st_size, "bytes")
