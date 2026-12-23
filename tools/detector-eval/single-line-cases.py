"""Draw the held-out set for "Two lines in one box, round 2" in docs/DETECTOR-EVAL.md.

Usage: python3 single-line-cases.py <output folder>
Run from the repository root. Needs Pillow and NumPy. Every picture holds one line
of text and no other text.
"""

import importlib.util
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

spec = importlib.util.spec_from_file_location("shadow", Path(__file__).with_name("shadow-cases.py"))
shadow = importlib.util.module_from_spec(spec)
spec.loader.exec_module(shadow)
sky, variety, rgb, SIZE = shadow.sky, shadow.variety, shadow.rgb, shadow.SIZE

NOTO = "/usr/share/fonts/noto/"
FONTS = {
    "thin-thick": NOTO + "NotoSerifDisplay-Italic.ttf",
    "medium": NOTO + "NotoSans-Medium.ttf",
    "narrow": "/usr/share/fonts/TTF/FiraSansCompressed-Bold.ttf",
    "serif": "/usr/share/fonts/liberation/LiberationSerif-BoldItalic.ttf",
    "script": "target/detector-eval/fonts/KaushanScript-Regular.ttf",
}
WORDS = "Slow morning tea"
CAPS = {"large": 56, "small": 26}
# The text and its shadow.
COLOURS = (
    ("#fdf6ff", "#14102a"),
    ("#ffd36e", "#2b1a05"),
    ("#0f1b14", "#f2f2ea"),
    ("#5c1030", "#fff0dc"),
    ("#8a97c4", "#101820"),
)
KINDS = ("plain", "soft-shadow", "hard-shadow")
DIRECTION = (1, 1)
QUALITY = 80


def main():
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    places = {
        "water": shadow.water(613),
        "clouds": sky.drawn_clouds(617),
        "night": np.clip(rgb("#2b3350") + 26 * variety.texture(619), 0, 255),
    }
    entries, pictures, unsure = [], 0, 0
    for font_name, path in FONTS.items():
        for size, cap in CAPS.items():
            line = shadow.cover(WORDS, path, cap, 220)
            letters = np.asarray(line, float) / 255
            left, top, right, bottom = line.getbbox()
            down = round(0.15 * (bottom - top))
            areas = {
                "neat": (left - 4, top - 4, right + 4, bottom + 4),
                "moved": (left - 4, top - 4 + down, right + 4, bottom + 4 + down),
            }
            for l, t, r, b in areas.values():
                assert l >= 0 and t >= 0 and r <= SIZE[0] and b <= SIZE[1]
            for colour, second in COLOURS:
                for place, background in places.items():
                    for kind in KINDS:
                        under = shadow.effect(kind, line, cap, DIRECTION)
                        picture = shadow.blend(background, second, under)
                        picture = shadow.blend(picture, colour, letters)
                        image = Image.fromarray(np.round(picture).astype(np.uint8))
                        name = "-".join((font_name, size, colour[1:], place, kind))
                        image.save(out / f"{name}.png")
                        image.save(out / f"{name}.jpg", quality=QUALITY)
                        pictures += 1
                        for box, (l, t, r, b) in areas.items():
                            failing = sky.failing_share(letters, colour, background, (l, t, r, b))
                            if 2 <= failing <= 12:
                                unsure += 1
                                continue
                            entries.append(
                                {
                                    "name": name,
                                    "group": kind,
                                    "font": font_name,
                                    "size": size,
                                    "fill": place,
                                    "colour": colour,
                                    "box": box,
                                    "area": (l, t, r - l, b - t),
                                    "truth": {"box": {"status": "fail" if failing > 5 else "pass"}},
                                }
                            )
    (out / "cases.json").write_text(json.dumps(entries, indent=1))
    print(pictures, "pictures,", len(entries), "boxes,", unsure, "left out as too close")


main()
