"""Draw the sets for "Shadow mistaken for an outline" in docs/DETECTOR-EVAL.md.

Usage: python3 shadow-cases.py <dev|held-out> <output folder>
Run from the repository root. Needs Pillow and NumPy.
"""

import importlib.util
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

spec = importlib.util.spec_from_file_location("sky", Path(__file__).with_name("sky-cases.py"))
sky = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sky)
variety, rgb, SIZE = sky.variety, sky.rgb, sky.SIZE

SETS = {
    "dev": {
        "words": "not to escape",
        "headlines": ("WE TRAVEL", "BUT FOR LIFE"),
        "fonts": variety.FONTS,
        # The line, the headlines and the shadow or outline.
        "colours": (
            ("#ffffff", "#edd093", "#000000"),
            ("#ffe14d", "#ffffff", "#1c2b55"),
            ("#10202c", "#7a1020", "#ffffff"),
        ),
        "direction": (1, 1),
        "seed": 401,
        "quality": 85,
        "mirrored": False,
    },
    "held-out": {
        "words": "only for you",
        "headlines": ("SUMMER DAYS", "BY THE SEA"),
        "fonts": sky.SETS["held-out"]["fonts"],
        "colours": (
            ("#fff8e7", "#ffb45c", "#101010"),
            ("#b8ffea", "#fff2a8", "#2a1238"),
            ("#3d1452", "#0b3d2e", "#f4f4f4"),
        ),
        "direction": (-1, 1),
        "seed": 509,
        "quality": 75,
        "mirrored": True,
    },
}
HEADLINE_FONT = "/usr/share/fonts/liberation/LiberationSans-Bold.ttf"
CAPS = {"large": 48, "small": 28}
SPACINGS = {"close": 0.15, "apart": 0.6}


def water(seed):
    """Uneven blue-green water with short dark waves."""
    broad = variety.texture(seed)
    waves = np.random.default_rng(seed).normal(0, 1, (SIZE[1], SIZE[0]))
    waves = Image.fromarray((np.clip(waves * 40 + 128, 0, 255)).astype(np.uint8))
    waves = np.asarray(waves.resize((SIZE[0] * 4, SIZE[1])).crop((0, 0, *SIZE)), float)
    waves = np.asarray(
        Image.fromarray(waves.astype(np.uint8)).filter(ImageFilter.GaussianBlur(1.5)), float
    )
    return np.clip(rgb("#3f9f94") + 45 * broad + (waves[..., None] - 128), 0, 255)


def cover(words, path, cap, top):
    """How much of each pixel the words cover, with their top at `top`."""
    size = next(
        size
        for size in range(10, 400)
        if (b := ImageFont.truetype(path, size).getbbox("S"))[3] - b[1] >= cap
    )
    font = ImageFont.truetype(path, size)
    left, above, right, _ = font.getbbox(words)
    image = Image.new("L", SIZE)
    at = ((SIZE[0] - right - left) // 2, top - above)
    ImageDraw.Draw(image).text(at, words, font=font, fill=255)
    return image


def effect(kind, line, cap, direction):
    """How strongly the second colour covers each pixel, under the line."""
    step = max(2, round(cap / 16))
    moved = Image.new("L", SIZE)
    moved.paste(line, (step * direction[0], step * direction[1]))
    if kind == "soft-shadow":
        return 0.55 * np.asarray(moved.filter(ImageFilter.GaussianBlur(step / 2)), float) / 255
    if kind == "hard-shadow":
        return np.asarray(moved, float) / 255
    if kind == "outline":
        return np.asarray(line.filter(ImageFilter.MaxFilter(2 * step + 1)), float) / 255
    if kind == "glow":
        wide = line.filter(ImageFilter.MaxFilter(2 * step + 1))
        return 0.55 * np.asarray(wide.filter(ImageFilter.GaussianBlur(step)), float) / 255
    return np.zeros((SIZE[1], SIZE[0]))


def blend(picture, colour, alpha):
    alpha = alpha[..., None]
    return picture * (1 - alpha) + rgb(colour) * alpha


def main():
    chosen, out = SETS[sys.argv[1]], Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    places = {"photo": sky.real_sky(chosen["mirrored"]), "water": water(chosen["seed"])}
    entries, pictures = [], 0
    for font_name, path in chosen["fonts"].items():
        for size, cap in CAPS.items():
            for spacing, gap in SPACINGS.items():
                line = cover(chosen["words"], path, cap, 220)
                left, top, right, bottom = line.getbbox()
                height, space = bottom - top, round(gap * cap)
                above = cover(chosen["headlines"][0], HEADLINE_FONT, cap, 0)
                above_height = above.getbbox()[3] - above.getbbox()[1]
                above = cover(
                    chosen["headlines"][0], HEADLINE_FONT, cap, top - space - above_height
                )
                below = cover(chosen["headlines"][1], HEADLINE_FONT, cap, bottom + space)
                more, down = height // 4, round(0.15 * height)
                areas = {
                    "neat": (left - 4, top - 4, right + 4, bottom + 4),
                    "grown": (left - more, top - more, right + more, bottom + more),
                    "moved": (left - 4, top - 4 + down, right + 4, bottom + 4 + down),
                }
                for colour, headline, second in chosen["colours"]:
                    for place, background in places.items():
                        for kind in ("plain", "soft-shadow", "hard-shadow", "outline", "glow"):
                            picture = background
                            for headlines in (above, below):
                                picture = blend(
                                    picture, headline, np.asarray(headlines, float) / 255
                                )
                            under = effect(kind, line, cap, chosen["direction"])
                            picture = blend(picture, second, under)
                            letters = np.asarray(line, float) / 255
                            picture = blend(picture, colour, letters)
                            image = Image.fromarray(np.round(picture).astype(np.uint8))
                            name = "-".join((font_name, size, spacing, colour[1:], place, kind))
                            image.save(out / f"{name}.png")
                            image.save(out / f"{name}.jpg", quality=chosen["quality"])
                            pictures += 1
                            # The result without the effect: an effect is never confirmed.
                            failing = sky.failing_share(
                                letters, colour, background, (left, top, right, bottom)
                            )
                            for box, (l, t, r, b) in areas.items():
                                l, t = max(0, l), max(0, t)
                                r, b = min(SIZE[0], r), min(SIZE[1], b)
                                entries.append(
                                    {
                                        "name": name,
                                        "group": kind,
                                        "font": font_name,
                                        "size": size,
                                        "fill": colour,
                                        "colour": colour,
                                        "box": box,
                                        "area": (l, t, r - l, b - t),
                                        "truth": {
                                            "box": {"status": "fail" if failing > 5 else "pass"}
                                        },
                                    }
                                )
    (out / "cases.json").write_text(json.dumps(entries, indent=1))
    print(pictures, "pictures,", len(entries), "boxes")


if __name__ == "__main__":
    main()
