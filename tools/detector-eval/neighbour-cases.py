"""Draw the sets for "Text from a neighbouring line" in docs/DETECTOR-EVAL.md.

Usage: python3 neighbour-cases.py <dev|held-out> <output folder>
Run from the repository root. Needs Pillow and NumPy.
"""

import importlib.util
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

spec = importlib.util.spec_from_file_location(
    "variety", Path(__file__).with_name("text-variety-cases.py")
)
variety = importlib.util.module_from_spec(spec)
spec.loader.exec_module(variety)
rgb, SIZE = variety.rgb, variety.SIZE

SETS = {
    "dev": {
        "words": ("Big brightly", "Happy dogs"),
        "fonts": variety.FONTS,
        "quality": 85,
        "noise": 101,
        "dark": "#203040",
        "strong": ("#ffffff", "#ffd000"),
        "faint": ("#50606e", "#7a4a52"),
    },
    "held-out": {
        "words": ("Jolly fishing", "Quiet bay trip"),
        "fonts": {
            "bold-serif": "/usr/share/fonts/TTF/DejaVuSerif-Bold.ttf",
            "light": "/usr/share/fonts/TTF/OpenSans-Light.ttf",
            "heavy": "target/detector-eval/fonts/PassionOne-Regular.ttf",
            "script": "target/detector-eval/fonts/DancingScript.ttf",
            "italic": "/usr/share/fonts/liberation/LiberationSans-BoldItalic.ttf",
        },
        "quality": 75,
        "noise": 131,
        "dark": "#2a1f38",
        "strong": ("#a8ff78", "#ffc1f0"),
        "faint": ("#6b5a7a", "#3f6a6a"),
    },
}
FONT_SIZES = {"large": 80, "small": 32}
SPACINGS = {"close": 0.8, "normal": 1.0}


def line(words, font, top):
    """The coverage of one line whose drawing origin is `top`, and its box."""
    image = Image.new("L", SIZE)
    draw = ImageDraw.Draw(image)
    draw.text((120, top), words, font=font, fill=255)
    left, upper, right, lower = image.getbbox()
    return np.asarray(image, float) / 255, (left, upper, right, lower)


def truth(own, neighbour, colour, background, area):
    """The correct result for the line the box is for. The neighbour's letters
    are neither text nor background."""
    left, top, right, bottom = area
    near = np.zeros(own.shape, bool)
    for dy in range(-2, 3):
        for dx in range(-2, 3):
            near |= np.roll((own > 0) | (neighbour > 0), (dy, dx), (0, 1))
    behind = background[top:bottom, left:right][~near[top:bottom, left:right]]
    a, b = variety.luminance(rgb(colour)), variety.luminance(np.round(behind))
    ratio = (np.maximum(a, b) + 0.05) / (np.minimum(a, b) + 0.05)
    failing = 100 * float((ratio < 4.5).mean())
    # Every line must be far from the limit, so that the answer is certain.
    assert failing == 0 or failing == 100, (colour, failing)
    return {"box": {"status": "fail" if failing else "pass"}}


def main():
    chosen, out = SETS[sys.argv[1]], Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    (strong, strong_2), (faint, faint_2) = chosen["strong"], chosen["faint"]
    pairs = {
        "faint by strong": (faint, strong),
        "strong by faint": (strong, faint),
        "strong by strong": (strong, strong_2),
        "faint by faint": (faint, faint_2),
        "strong alone": (strong, None),
        "faint alone": (faint, None),
    }
    places = {
        "flat": variety.flat(chosen["dark"]),
        "photo": np.clip(rgb(chosen["dark"]) + 12 * variety.texture(chosen["noise"]), 0, 255),
    }
    entries, pictures = [], 0
    for font_name, path in chosen["fonts"].items():
        for size, pixels in FONT_SIZES.items():
            font = ImageFont.truetype(path, pixels)
            for spacing, factor in SPACINGS.items():
                for side, way in (("above", -1), ("below", 1)):
                    own, box = line(chosen["words"][0], font, 220)
                    step = round(way * factor * pixels)
                    other, _ = line(chosen["words"][1], font, 220 + step)
                    for pair, (colour, beside) in pairs.items():
                        for place, background in places.items():
                            second = other if beside else np.zeros_like(other)
                            image = background.copy()
                            for cover, ink in ((second, beside or colour), (own, colour)):
                                cover = cover[..., None]
                                image = image * (1 - cover) + rgb(ink) * cover
                            image = Image.fromarray(np.round(image).astype(np.uint8))
                            name = "-".join(
                                (pair.replace(" ", "_"), font_name, size, spacing, side, place)
                            )
                            image.save(out / f"{name}.png")
                            image.save(out / f"{name}.jpg", quality=chosen["quality"])
                            pictures += 1
                            left, top, right, bottom = box
                            height = bottom - top
                            moved = way * round(0.25 * height)
                            grown = lambda by: (left - by, top - by, right + by, bottom + by)
                            areas = {
                                "neat": grown(4),
                                "grown 10%": grown(round(0.1 * height)),
                                "grown 25%": grown(round(0.25 * height)),
                                "grown 50%": grown(round(0.5 * height)),
                                "moved": (left - 4, top - 4 + moved, right + 4, bottom + 4 + moved),
                            }
                            for kind, area in areas.items():
                                l, t, r, b = area
                                assert l >= 0 and t >= 0 and r <= SIZE[0] and b <= SIZE[1]
                                entries.append(
                                    {
                                        "name": name,
                                        "group": pair,
                                        "font": font_name,
                                        "size": size,
                                        "fill": spacing,
                                        "colour": colour,
                                        "box": kind,
                                        "area": (l, t, r - l, b - t),
                                        "truth": truth(own, second, colour, background, area),
                                    }
                                )
    (out / "cases.json").write_text(json.dumps(entries, indent=1))
    print(pictures, "pictures,", len(entries), "boxes")


main()
