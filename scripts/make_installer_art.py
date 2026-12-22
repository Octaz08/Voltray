#!/usr/bin/env python3
"""Draws the setup wizard's side picture (installer/welcome.bmp, 164x314, the
size Windows shows at 100%). Only soft shapes, so it still looks right when
Windows stretches it at 125% or 150%. Needs Pillow."""
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "app" / "scripts"))
import make_ico  # noqa: E402

W, H, K = 164, 314, 4  # drawn 4x larger, then scaled down smoothly


def main(out: Path) -> None:
    w, h = W * K, H * K
    img = Image.new("RGB", (w, h))
    top, bottom = (16, 20, 28), (27, 36, 51)
    px = img.load()
    for y in range(h):
        t = y / (h - 1)
        c = tuple(round(a + (b - a) * t) for a, b in zip(top, bottom))
        for x in range(w):
            px[x, y] = c

    # The app's icon, with a soft glow.
    side = 84 * K
    x, y = (w - side) // 2, 98 * K
    glow = Image.new("RGBA", (w, h), (0xFF, 0xD9, 0x1A, 0))
    ImageDraw.Draw(glow).rounded_rectangle((x, y, x + side, y + side), 20 * K, fill=(0xFF, 0xD9, 0x1A, 80))
    glow = glow.filter(ImageFilter.GaussianBlur(18 * K))
    img.paste(glow, (0, 0), glow)
    icon = make_ico.logo(side)
    img.paste(icon, (x, y), icon)

    img = img.resize((W, H), Image.LANCZOS)
    out.parent.mkdir(parents=True, exist_ok=True)
    img.save(out, "BMP")


if __name__ == "__main__":
    main(Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "installer" / "welcome.bmp")
