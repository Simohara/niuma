# Builds runtime assets from the generated masters in design/, each cut to a coarse 256-colour palette
# (the look was compared side by side and accepted; it packs several times smaller than full colour):
#   design/app-icon.png -> niuma/assets/app-icon.png, the title bar's copy: 96 px (32 px at up to 300 % scale).
#                          The executable's icon is tools/make-icon.py's.
#   design/coin.png     -> niuma/assets/coin.png (192), edge fringe removed by a fitted circular mask
#   niuma/assets/coin-grey.png is hand-made: it is only cut to the palette, in place.
# Usage: python tools/make-assets.py
from pathlib import Path
from PIL import Image, ImageDraw

root = Path(__file__).resolve().parent.parent
assets = root / "niuma" / "assets"


def save(image, name):
    coarse = image.quantize(256, method=Image.Quantize.FASTOCTREE)
    # The palette keeps only the colours that came out, often far fewer than 256.
    coarse.remap_palette(sorted(index for _, index in coarse.getcolors())).save(assets / name, optimize=True)


icon = Image.open(root / "design" / "app-icon.png").convert("RGBA")
save(icon.resize((96, 96), Image.LANCZOS), "app-icon.png")

coin = Image.open(root / "design" / "coin.png").convert("RGBA")
# Fit the circle to the solid body (alpha > 240) so the semi-transparent halo/fringe is cut away.
solid = coin.getchannel("A").point(lambda a: 255 if a > 240 else 0)
l, t, r, b = solid.getbbox()
inset = 4
scale = 4  # supersampled mask for a smooth edge
mask = Image.new("L", (coin.width * scale, coin.height * scale), 0)
ImageDraw.Draw(mask).ellipse([(l + inset) * scale, (t + inset) * scale, (r - inset) * scale, (b - inset) * scale], fill=255)
mask = mask.resize(coin.size, Image.LANCZOS)
coin.putalpha(mask)
coin = coin.crop((l, t, r, b))
side = max(coin.size)
square = Image.new("RGBA", (side, side), (0, 0, 0, 0))
square.paste(coin, ((side - coin.width) // 2, (side - coin.height) // 2))
save(square.resize((192, 192), Image.LANCZOS), "coin.png")

save(Image.open(assets / "coin-grey.png").convert("RGBA"), "coin-grey.png")
print("assets written")
