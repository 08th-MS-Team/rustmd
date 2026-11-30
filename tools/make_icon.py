"""Generates src/resources/app.ico: a rounded square with two panes (source lines | rendered heading).

Usage: python3 tools/make_icon.py   (needs Pillow)
"""
from pathlib import Path

from PIL import Image, ImageDraw

S = 1024  # drawn large, then downscaled per icon size
BG = (37, 99, 235, 255)
PANE = (255, 255, 255, 255)
LINE = (147, 172, 230, 255)
HEAD = (37, 99, 235, 255)


def draw() -> Image.Image:
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((40, 40, S - 40, S - 40), radius=190, fill=BG)
    # Two panes.
    top, bottom = 210, S - 210
    d.rounded_rectangle((170, top, 490, bottom), radius=40, fill=PANE)
    d.rounded_rectangle((534, top, 854, bottom), radius=40, fill=PANE)
    # Left: source lines.
    y = top + 70
    for w in (220, 160, 200, 120, 190):
        d.rounded_rectangle((220, y, 220 + w, y + 40), radius=20, fill=LINE)
        y += 95
    # Right: a heading and text.
    d.rounded_rectangle((584, top + 60, 804, top + 140), radius=24, fill=HEAD)
    y = top + 200
    for w in (220, 180, 210, 140):
        d.rounded_rectangle((584, y, 584 + w, y + 34), radius=17, fill=LINE)
        y += 80
    return img


def main() -> None:
    out = Path(__file__).resolve().parent.parent / "src" / "resources" / "app.ico"
    big = draw()
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    big.resize((256, 256), Image.LANCZOS).save(out, sizes=[(s, s) for s in sizes])
    print(out)


if __name__ == "__main__":
    main()
