"""Draw the "Text whose colour varies" cases from docs/DETECTOR-EVAL.md.

Usage: python3 colour-drift-cases.py <bold .ttf> <output folder> [words] [quality]
Needs Pillow. Writes a PNG and a JPEG per case, plus cases.json.
"""

import json
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

WORDS = sys.argv[3] if len(sys.argv) > 3 else "Think less"
QUALITY = int(sys.argv[4]) if len(sys.argv) > 4 else 85
CAP_HEIGHT = 80
MARGIN = 60
PAD = 8
DARK, PALE = "#12343f", "#ebebeb"


def rgb(value):
    return tuple(int(value[i : i + 2], 16) for i in (1, 3, 5))


def mix(a, b, t):
    t = min(max(t, 0.0), 1.0)
    return tuple(round(p + (q - p) * t) for p, q in zip(a, b))


def ramp(size, box, start, end, vertical=False):
    """A fill that goes from start to end across the text box."""
    image = Image.new("RGB", size)
    draw = ImageDraw.Draw(image)
    low, high = (box[1], box[3]) if vertical else (box[0], box[2])
    for i in range(size[1] if vertical else size[0]):
        colour = mix(rgb(start), rgb(end), (i - low) / (high - 1 - low))
        line = (0, i, size[0], i) if vertical else (i, 0, i, size[1])
        draw.line(line, fill=colour)
    return image


def main():
    font_path, out = sys.argv[1], Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    size = next(
        s
        for s in range(40, 300)
        if (b := ImageFont.truetype(font_path, s).getbbox("T"))[3] - b[1] >= CAP_HEIGHT
    )
    font = ImageFont.truetype(font_path, size)
    left, top, right, bottom = font.getbbox(WORDS)
    canvas = (right - left + 2 * MARGIN, bottom - top + 2 * MARGIN)
    origin = (MARGIN - left, MARGIN - top)
    mask = Image.new("L", canvas)
    ImageDraw.Draw(mask).text(origin, WORDS, font=font, fill=255)
    box = mask.getbbox()
    middle = (box[1] + box[3]) // 2
    stem = next(i for i in range(box[0], box[2]) if mask.getpixel((i, box[3] - 5)) > 128)
    stroke = 0
    while mask.getpixel((stem + stroke, box[3] - 5)) > 128:
        stroke += 1

    def flat(colour):
        return Image.new("RGB", canvas, rgb(colour))

    def sky():
        image, half = flat(DARK), (box[0] + box[2]) // 2
        draw = ImageDraw.Draw(image)
        for x in range(canvas[0]):
            draw.line((x, 0, x, canvas[1]), fill=mix(rgb(DARK), rgb("#e8e8e8"), (x - half) / 40))
        return image

    def disc(centre_x, colour=PALE):
        image = flat(DARK)
        ImageDraw.Draw(image).ellipse(
            (centre_x - 50, middle - 50, centre_x + 49, middle + 49), fill=rgb(colour)
        )
        return image

    def stripe(left, right):
        image, y = flat(DARK), middle - stroke // 2
        ImageDraw.Draw(image).rectangle((left, y, right - 1, y + stroke - 1), fill=rgb(PALE))
        return image

    centre = (box[0] + box[2]) // 2
    white, light = "#ffffff", "#d2d2d2"
    cases = [
        ("G1", (white, light), False, flat(DARK), "pass"),
        ("G2", (white, "#b4b4b4"), True, flat(DARK), "pass"),
        ("G3", ("#ffd200", "#ff5a5a"), False, flat("#0b1030"), "pass"),
        ("G4", (white, "#808080"), False, flat("#707070"), "fail"),
        ("N1", (white, white), False, sky(), "fail"),
        ("N2", (white, white), False, disc(centre), "not-pass"),
        ("N3", (white, white), False, stripe(box[0], box[2]), "not-pass"),
        ("N4", (white, light), False, disc(box[2] - 60), "not-pass"),
        ("N5", (white, white), False, stripe(centre - 140, centre + 140), "not-pass"),
        ("N6", (white, light), False, disc(box[2] - 60, "#d7d7d7"), "not-pass"),
    ]
    entries = []
    for name, (start, end), vertical, background, required in cases:
        background.paste(ramp(canvas, box, start, end, vertical), mask=mask)
        background.save(out / f"{name}.png")
        background.save(out / f"{name}.jpg", quality=QUALITY)
        for file in (f"{name}.png", f"{name}.jpg"):
            entries.append(
                {
                    "file": file,
                    "required": required,
                    "colour": start[1:],
                    "area": [
                        box[0] - PAD,
                        box[1] - PAD,
                        box[2] - box[0] + 2 * PAD,
                        box[3] - box[1] + 2 * PAD,
                    ],
                }
            )
    (out / "cases.json").write_text(json.dumps(entries, indent=1))
    print("size", size, "canvas", canvas, "box", box, "stroke", stroke)


main()
