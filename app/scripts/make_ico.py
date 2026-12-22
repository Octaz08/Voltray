# Draws Voltray's logo (a V whose right side is a lightning bolt, black on
# yellow) as the exe's icon and the notifications' picture.
# Usage: python3 scripts/make_ico.py assets/voltray.ico assets/voltray.png  (needs Pillow)
# The app and the setup draw the same small shape themselves: setup/src/logo.rs.
from PIL import Image, ImageDraw
import sys

YELLOW, BLACK = (0xFF, 0xD9, 0x1A, 255), (0x15, 0x13, 0x0A, 255)
# In a box of 100: corner radius, rounding of the shape, left side, bolt.
BIG = (23, 3, [(14, 24), (32, 24), (46.5, 64), (42, 78), (34, 78)],
       [(62, 24), (86, 24), (74, 45), (84, 45), (48, 79), (57, 54), (51, 54)])
# 24 pixels and under: bolder, so it still reads on the taskbar.
SMALL = (20, 2, [(8, 20), (30, 20), (46, 62), (40, 82), (31, 82)],
         [(63, 20), (92, 20), (79, 45), (90, 45), (49, 84), (60, 55), (52, 55)])


def logo(side):
    radius, stroke, *shapes = SMALL if side <= 24 else BIG
    big = side * 16 if side <= 64 else side * 8
    k = big / 100
    img = Image.new("RGBA", (big, big), YELLOW[:3] + (0,))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((0, 0, big - 1, big - 1), radius * k, fill=YELLOW)
    for shape in shapes:
        pts = [(x * k, y * k) for x, y in shape]
        d.polygon(pts, fill=BLACK)
        r = stroke * k / 2
        for (x0, y0), (x1, y1) in zip(pts, pts[1:] + pts[:1]):
            d.line((x0, y0, x1, y1), fill=BLACK, width=round(2 * r))
            d.ellipse((x0 - r, y0 - r, x0 + r, y0 + r), fill=BLACK)
    return img.resize((side, side), Image.BOX)


if __name__ == "__main__":
    sizes = [16, 20, 24, 32, 40, 48, 64, 256]
    pics = [logo(s) for s in sizes]
    pics[-1].save(sys.argv[1], sizes=[(s, s) for s in sizes], append_images=pics[:-1])
    logo(256).save(sys.argv[2], optimize=True)
