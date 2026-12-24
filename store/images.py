#!/usr/bin/env python3
"""The package's pictures, from the app's icon. Usage: images.py <folder>"""
import sys
from pathlib import Path

from PIL import Image

LOGO = Path(__file__).resolve().parent.parent / "app" / "assets" / "voltray.png"
SCALES = (100, 125, 150, 200, 400)


def picture(size, share):
    """The logo on a see-through square, `share` of its width."""
    logo = Image.open(LOGO).convert("RGBA")
    side = max(1, round(size * share))
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    at = (size - side) // 2
    out.paste(logo.resize((side, side), Image.LANCZOS), (at, at))
    return out


def main(folder):
    folder.mkdir(parents=True, exist_ok=True)
    for name, base, share in (("StoreLogo", 50, 1.0), ("Square44x44Logo", 44, 1.0), ("Square150x150Logo", 150, 0.6)):
        for scale in SCALES:
            size = int(base * scale / 100 + 0.5)
            picture(size, share).save(folder / f"{name}.scale-{scale}.png")
    # The taskbar, Start and Settings > Apps, without a coloured square behind.
    for size in (16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256):
        for form in ("", "_altform-unplated", "_altform-lightunplated"):
            picture(size, 1.0).save(folder / f"Square44x44Logo.targetsize-{size}{form}.png")


main(Path(sys.argv[1]))
