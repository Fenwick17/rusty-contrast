"""Draw `bars-held-out` for "Letters hidden behind bars" in docs/DETECTOR-EVAL.md.

Usage: python3 bars-cases.py <output folder>
Run from the repository root. Needs Pillow and NumPy. Every picture holds one line
of text. Half of them have 1 to 4 solid bars behind it, of nearly the text's
colour, and each of those has a twin without them. The script font is Lobster
(SIL OFL 1.1), put by hand into target/detector-eval/fonts.
"""

import importlib.util
import json
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter


def script(name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(f"{name}.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


patches = script("patch-cases")
sky = script("sky-cases")
rgb = patches.rgb

WORDS = "Golden river walk"
FONTS = {
    "thin": "/usr/share/fonts/TTF/FiraSans-ExtraLight.ttf",
    "regular": "/usr/share/fonts/noto/NotoSerif-Regular.ttf",
    "oblique": "/usr/share/fonts/TTF/DejaVuSans-Oblique.ttf",
    "heavy": "/usr/share/fonts/TTF/FiraSans-Heavy.ttf",
    "script": "target/detector-eval/fonts/Lobster-Regular.ttf",
}
CAPS = (48, 72, 104, 160)
# The text and its background.
COLOURS = (("#eaf7d0", "#2a1633"), ("#1d2b10", "#e2dcec"))
COUNTS = (1, 2, 3, 4)
WIDTHS = {"narrow": 0.55, "wide": 1.0}
LEVELS = (7, 10, 12, 14, 16, 18, 21, 24)
SEED = 90210
QUALITY = 78
# The check's own numbers (`FlatConfig`, `PATCH_DEPTHS`, `USUAL_STROKE_PERCENT`).
MAX_FAILING, TOLERANCE, PATCH_DEPTHS, USUAL_PERCENT = 5, 12, 2.25, 75


def usual_stroke(letters):
    """The depth of the usual stroke of the letters alone, in whole pixels."""
    # A white rim is not needed: the text never touches the side of the picture.
    left = Image.fromarray(np.uint8(letters >= 0.5) * 255)
    depth = np.zeros(letters.shape, int)
    while (now := np.asarray(left) > 0).any():
        depth += now
        left = left.filter(ImageFilter.MinFilter(3))
    around = np.asarray(Image.fromarray(depth.astype(np.int32)).convert("I"))
    highest = np.max(
        [np.roll(around, (dy, dx), (0, 1)) for dy in (-1, 0, 1) for dx in (-1, 0, 1)], axis=0
    )
    middles = np.sort(depth[(depth > 0) & (highest <= depth)])
    return int(middles[len(middles) * USUAL_PERCENT // 100])


def draw_one(job):
    out, number, font_name, cap, (fill, behind) = job
    random = np.random.default_rng(SEED + number)
    font = patches.font_of_cap(FONTS[font_name], cap)
    l, t, r, b = font.getbbox(WORDS)
    space = round(0.8 * cap) + 12
    size = (r - l + 2 * space, b - t + 2 * space)
    text = Image.new("L", size)
    ImageDraw.Draw(text).text((space - l, space - t), WORDS, font=font, fill=255)
    left, top, right, bottom = text.getbbox()
    ink = np.asarray(text, float) / 255
    usual = usual_stroke(ink)
    pad, more, down = round(0.12 * cap), round(0.5 * cap), round(0.15 * (bottom - top))
    boxes = {
        "tight": (left, top, right, bottom),
        "neat": (left - pad, top - pad, right + pad, bottom + pad),
        "grown": (left - more, top - more, right + more, bottom + more),
        "moved": (left - pad, top - pad + down, right + pad, bottom + pad + down),
    }
    for x0, y0, x1, y1 in boxes.values():
        assert x0 >= 0 and y0 >= 0 and x1 <= size[0] and y1 <= size[1]

    entries = []
    plans = [(count, width) for count in COUNTS for width in WIDTHS]
    for index, (count, width_name) in enumerate(plans):
        soft = (index // 2 + index + number) % 2 == 1
        noise = Image.fromarray(random.integers(0, 256, (4, 14, 3), np.uint8))
        noise = np.asarray(noise.resize(size, Image.Resampling.BICUBIC), float) / 127.5 - 1
        plain = np.clip(rgb(behind) + 14 * noise, 0, 255)

        levels = LEVELS[(3 * index + number) % len(LEVELS)]
        towards = np.sign(rgb(behind) - rgb(fill))
        steps = random.integers(0, levels + 1, 3)
        steps[random.integers(3)] = levels
        near = rgb(fill) + towards * steps
        assert np.abs(near - rgb(fill)).max() == levels and 0 <= near.min() and near.max() <= 255

        width = round(WIDTHS[width_name] * cap)
        inset = round(0.05 * (bottom - top))
        high = (top + inset, bottom - inset)
        pitch = (right - left) / count
        free = pitch - width
        assert free >= 4, (font_name, cap, count, width_name)
        barred = plain.copy()
        for bar in range(count):
            shift = random.uniform(-0.4, 0.4) * free
            x = round(left + pitch * (bar + 0.5) - width / 2 + shift)
            barred[high[0] : high[1], x : x + width] = near
        bar_depth = (min(width, high[1] - high[0]) + 1) // 2

        for bars, background in ((count, barred), (0, plain)):
            image = background * (1 - ink[..., None]) + rgb(fill) * ink[..., None]
            image = Image.fromarray(np.round(image).astype(np.uint8))
            if soft:
                small = (round(size[0] * 0.6), round(size[1] * 0.6))
                image = image.resize(small, Image.Resampling.LANCZOS)
                image = image.resize(size, Image.Resampling.BICUBIC)
            name = "-".join(
                (font_name, str(cap), fill[1:], f"{count}{width_name}", "bars" if bars else "none")
            )
            image.save(out / f"{name}.png")
            image.save(out / f"{name}.jpg", quality=QUALITY)
            for kind, area in boxes.items():
                failing = sky.failing_share(ink, fill, background, area)
                assert bars or failing == 0
                x0, y0, x1, y1 = area
                entries.append(
                    {
                        "name": name,
                        "group": "bars" if bars else "no bars",
                        "font": font_name,
                        "size": str(cap),
                        "fill": "solid",
                        "colour": fill,
                        "box": kind,
                        "area": (x0, y0, x1 - x0, y1 - y0),
                        "soft": soft,
                        "bars": bars,
                        "width": width_name if bars else None,
                        "levels": levels if bars else None,
                        "usual_stroke": usual,
                        "bar_depth": bar_depth if bars else None,
                        "far_thicker": bool(bars) and bar_depth > PATCH_DEPTHS * usual + 1,
                        "near": bool(bars) and levels <= TOLERANCE,
                        "truth": {
                            "box": {
                                "status": "fail" if failing > MAX_FAILING else "pass",
                                "failing_pct": round(failing, 4),
                            }
                        },
                    }
                )
    return entries


def main():
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    jobs = [(font, cap, colours) for font in FONTS for cap in CAPS for colours in COLOURS]
    with ProcessPoolExecutor() as pool:
        parts = pool.map(draw_one, [(out, number, *job) for number, job in enumerate(jobs)])
        entries = [entry for part in parts for entry in part]
    (out / "cases.json").write_text(json.dumps(entries, indent=1))
    print(len({entry["name"] for entry in entries}), "pictures,", len(entries), "boxes")


if __name__ == "__main__":
    main()
