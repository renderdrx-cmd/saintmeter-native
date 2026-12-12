#!/usr/bin/env python3
"""draw the saintMeter app icon and write the files the builds want.

the drawing is the one the older webview build had: a dark rounded square with
a short dashed line at the top and a light grey line chart across it. the gear
stays the settings button inside the app; it is not the identity.

python tools/make_icons.py

writes assets/icon-1024.png (the mac bundle takes its icns from it),
assets/icon-256.png (the window icon the app sets) and assets/saintmeter.ico
(16 to 256 px, the windows resource, the setup and the start menu entry).
"""

import os

from PIL import Image, ImageDraw

S = 1024
HERE = os.path.dirname(os.path.abspath(__file__))
ASSETS = os.path.join(HERE, "..", "assets")

BG = (27, 27, 27, 255)      # 1b1b1b
EDGE = (44, 44, 44, 255)    # 2c2c2c
DASH = (74, 74, 74, 255)    # 4a4a4a
LINE = (233, 233, 233, 255)  # e9e9e9

SIZES = (16, 24, 32, 48, 64, 128, 256)


def base():
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    pad, rad = 64, 190
    d.rounded_rectangle([pad, pad, S - pad, S - pad], radius=rad, fill=BG)
    d.rounded_rectangle([pad, pad, S - pad, S - pad], radius=rad, outline=EDGE, width=6)

    # a short dashed line near the top.
    x, x1, ty = 220, S - 220, 402
    while x < x1:
        d.line([x, ty, min(x + 22, x1), ty], fill=DASH, width=6)
        x += 46

    # the chart, with a dot at each end.
    pts = [(220, 690), (340, 545), (445, 625), (555, 395), (660, 500), (804, 442)]
    d.line(pts, fill=LINE, width=15, joint="curve")
    for p in (pts[0], pts[-1]):
        d.ellipse([p[0] - 7, p[1] - 7, p[0] + 7, p[1] + 7], fill=LINE)

    return img


def resized(img, size):
    r = img.resize((size, size), Image.LANCZOS)
    alpha = r.getchannel("A")
    p = r.convert("RGB").quantize(colors=16, method=Image.MEDIANCUT, dither=Image.NONE)
    out = p.convert("RGBA")
    out.putalpha(alpha)
    return out


def main():
    os.makedirs(ASSETS, exist_ok=True)
    img = base()
    frames = [resized(img, s) for s in SIZES]

    img.save(os.path.join(ASSETS, "icon-1024.png"), optimize=True)
    img.resize((256, 256), Image.LANCZOS).save(
        os.path.join(ASSETS, "icon-256.png"), optimize=True
    )
    frames[-1].save(
        os.path.join(ASSETS, "saintmeter.ico"),
        format="ICO",
        sizes=[(s, s) for s in SIZES],
        append_images=frames[:-1],
    )
    print("wrote", os.path.normpath(os.path.join(ASSETS, "icon-1024.png")))
    print("wrote", os.path.normpath(os.path.join(ASSETS, "icon-256.png")))
    print("wrote", os.path.normpath(os.path.join(ASSETS, "saintmeter.ico")))


if __name__ == "__main__":
    main()
