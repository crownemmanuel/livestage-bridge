#!/usr/bin/env python3
"""Draw the app icon (a crescent moon and stars over a deep-blue night, a thin projector beam) to app-icon.png.

    /usr/bin/python3 scripts/make-app-icon.py && pnpm tauri icon app-icon.png
"""
import math, random
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

S = 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
bg = Image.new("RGBA", (S, S))
d = ImageDraw.Draw(bg)
for y in range(S):  # night gradient
    t = y / S
    d.line([(0, y), (S, y)], fill=(int(10 + 18 * t), int(16 + 30 * t), int(48 + 60 * t), 255))
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle((40, 40, S - 40, S - 40), radius=210, fill=255)
img.paste(bg, (0, 0), mask)
d = ImageDraw.Draw(img)
random.seed(7)
for _ in range(70):
    x, y = random.randint(120, S - 120), random.randint(120, S - 300)
    r = random.choice([2, 2, 3, 4])
    d.ellipse((x - r, y - r, x + r, y + r), fill=(255, 255, 240, random.randint(140, 255)))
# crescent moon
moon = Image.new("L", (S, S), 0)
md = ImageDraw.Draw(moon)
md.ellipse((330, 220, 690, 580), fill=255)
md.ellipse((430, 170, 790, 530), fill=0)
glow = moon.filter(ImageFilter.GaussianBlur(28))
img.paste((255, 236, 180, 255), (0, 0), Image.eval(glow, lambda v: int(v * 0.5)))
img.paste((255, 244, 210, 255), (0, 0), moon)
# skyline
sky = [(80, 860), (200, 800), (300, 830), (380, 760), (460, 790), (560, 720), (640, 770), (760, 740), (860, 800), (944, 780), (944, 984), (80, 984)]
hill = Image.new("L", (S, S), 0)
ImageDraw.Draw(hill).polygon(sky, fill=255)
hill = Image.composite(hill, Image.new("L", (S, S), 0), mask)
img.paste((6, 9, 22, 255), (0, 0), hill)
img.save(Path(__file__).resolve().parent.parent / "app-icon.png")
