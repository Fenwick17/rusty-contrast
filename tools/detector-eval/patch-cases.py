"""Draw the sets for "Letters hidden by their own colour" in docs/DETECTOR-EVAL.md.

Usage: python3 patch-cases.py <regular|dev|held-out> <output folder>
"regular" is the part of "dev" without very large letters, which take most of the time.
Run from the repository root. Needs Pillow and NumPy.

Each picture is one line of text. In most of them something of the text's own
colour lies behind a few letters, so they cannot be read. The rest of the
background is always far from the limit, so hidden letters are the only problem.
The pictures are cut close to the text: only the size of the text in pixels
matters to the check, not how large the photo round it is.
"""

import importlib.util
import json
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

spec = importlib.util.spec_from_file_location(
    "variety", Path(__file__).with_name("text-variety-cases.py")
)
variety = importlib.util.module_from_spec(spec)
spec.loader.exec_module(variety)
rgb = variety.rgb

TTF, NOTO = "/usr/share/fonts/TTF/", "/usr/share/fonts/noto/"
SETS = {
    "dev": {
        "words": "Summer sale today",
        # Where the hidden letters start.
        "start": 7,
        "fonts": {
            "bold": "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
            "regular": "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
            "light": TTF + "FiraSans-Light.ttf",
            "high-contrast": NOTO + "NotoSerifDisplay-Regular.ttf",
            "serif": "/usr/share/fonts/liberation/LiberationSerif-Regular.ttf",
            "script": "target/detector-eval/fonts/Pacifico-Regular.ttf",
            "comic": variety.FONTS["comic"],
            "black": NOTO + "NotoSans-Black.ttf",
        },
        "caps": (10, 16, 28, 60, 130, 300),
        "colours": (("#ffffff", "#183540"), ("#101418", "#d9dfe2")),
        "seed": 401,
        "quality": 85,
    },
    "held-out": {
        "words": "Open every weekend",
        "start": 5,
        "fonts": {
            "bold": TTF + "OpenSans-ExtraBold.ttf",
            "regular": TTF + "DejaVuSans.ttf",
            "light": NOTO + "NotoSans-Thin.ttf",
            "high-contrast": NOTO + "NotoSerifDisplay-Black.ttf",
            "serif": TTF + "DejaVuSerif-Bold.ttf",
            "script": "target/detector-eval/fonts/DancingScript.ttf",
            "condensed": TTF + "OpenSans-CondensedBold.ttf",
            "black": "target/detector-eval/fonts/PassionOne-Regular.ttf",
        },
        "caps": (12, 20, 36, 80, 170, 360),
        "colours": (("#fff3c4", "#3a1f4d"), ("#4a0d16", "#e6e2d3")),
        "seed": 733,
        "quality": 75,
    },
}
SETS["regular"] = SETS["dev"] | {"only": (10, 28, 60)}
SHAPES = ("block", "round", "cloud")


def font_of_cap(path, cap):
    for size in range(6, 1200):
        font = ImageFont.truetype(path, size)
        box = font.getbbox("S")
        if box[3] - box[1] >= cap:
            return font
    raise ValueError(path)


def patch(shape, size, box, random):
    """How much of each pixel the thing behind the letters covers."""
    left, top, right, bottom = box
    image = Image.new("L", size)
    draw = ImageDraw.Draw(image)
    tall = bottom - top
    if shape == "block":
        draw.rectangle(box, fill=255)
    elif shape == "round":
        # An ellipse round the box, so its corners are covered too.
        wide, high = 0.21 * (right - left), 0.21 * tall
        draw.ellipse((left - wide, top - high, right + wide, bottom + high), fill=255)
    else:
        draw.rectangle(box, fill=255)
        for _ in range(10):
            x, y = random.uniform(left, right), random.choice((top, bottom))
            r = tall * random.uniform(0.15, 0.35)
            draw.ellipse((x - r, y - r, x + r, y + r), fill=255)
        image = image.filter(ImageFilter.GaussianBlur(tall * 0.03))
    return np.asarray(image, float)[..., None] / 255


def draw_one(job):
    chosen, out, font_name, cap, colours, soft, number = job
    random = np.random.default_rng(chosen["seed"] + number)
    fill, behind = colours
    words, start = chosen["words"], chosen["start"]
    font = font_of_cap(chosen["fonts"][font_name], cap)
    l, t, r, b = font.getbbox(words)
    space = round(1.2 * cap) + 12
    size = (r - l + 2 * space, b - t + 2 * space)
    at = (space - l, space - t)
    text = Image.new("L", size)
    ImageDraw.Draw(text).text(at, words, font=font, fill=255)
    text_box = text.getbbox()
    ink = np.asarray(text, float)[..., None] / 255
    noise = np.asarray(
        Image.fromarray(
            random.integers(0, 256, (4, 14, 3), np.uint8)
        ).resize(size, Image.Resampling.BICUBIC),
        float,
    ) / 127.5 - 1
    background = np.clip(rgb(behind) + 14 * noise, 0, 255)

    entries = []
    for hidden in (0, 1, 2, 4):
        for shape in SHAPES if hidden else ("none",):
            image = background
            if hidden:
                x0 = at[0] + font.getlength(words[:start])
                x1 = at[0] + font.getlength(words[: start + hidden])
                letters = Image.new("L", size)
                ImageDraw.Draw(letters).text(
                    (x0, at[1]), words[start : start + hidden], font=font, fill=255
                )
                _, top, _, bottom = letters.getbbox()
                more = max(1, 0.06 * cap)
                box = (x0 - more, top - more, x1 + more, bottom + more)
                cover = patch(shape, size, box, random)
                # A real cloud or lamp is nearly, not exactly, the text's colour.
                near = np.clip(rgb(fill) + random.integers(-7, 8, 3), 0, 255)
                image = image * (1 - cover) + near * cover
            image = image * (1 - ink) + rgb(fill) * ink
            image = Image.fromarray(np.round(image).astype(np.uint8))
            if soft:
                # Made smaller and larger again, as shared pictures often are.
                small = (max(1, round(size[0] * 0.6)), max(1, round(size[1] * 0.6)))
                image = image.resize(small, Image.Resampling.LANCZOS)
                image = image.resize(size, Image.Resampling.BICUBIC)
            name = "-".join(
                (font_name, str(cap), fill[1:], "soft" if soft else "sharp", f"{hidden}{shape}")
            )
            image.save(out / f"{name}.png")
            image.save(out / f"{name}.jpg", quality=chosen["quality"])
            left, top, right, bottom = text_box
            pad, more = max(2, round(0.12 * cap)), round(0.5 * cap)
            for kind, by in (("tight", 0), ("neat", pad), ("grown", more)):
                entries.append(
                    {
                        "name": name,
                        "group": f"{hidden} hidden",
                        "font": font_name,
                        "size": str(cap),
                        "fill": shape,
                        "colour": fill,
                        "box": kind,
                        "area": (
                            left - by,
                            top - by,
                            right - left + 2 * by,
                            bottom - top + 2 * by,
                        ),
                        "truth": {"box": {"status": "fail" if hidden else "pass"}},
                    }
                )
    return entries


def main():
    chosen, out = SETS[sys.argv[1]], Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    jobs = [
        (chosen, out, font, cap, colours, soft)
        for font in chosen["fonts"]
        for cap in chosen["caps"]
        for colours in chosen["colours"]
        for soft in (False, True)
    ]
    # Numbered before any are left out, so "regular" has the same pictures as "dev".
    only = chosen.get("only", chosen["caps"])
    jobs = [(*job, number) for number, job in enumerate(jobs) if job[3] in only]
    with ProcessPoolExecutor() as pool:
        parts = pool.map(draw_one, jobs)
        entries = [entry for part in parts for entry in part]
    (out / "cases.json").write_text(json.dumps(entries, indent=1))
    print(len({entry["name"] for entry in entries}), "pictures,", len(entries), "boxes")


if __name__ == "__main__":
    main()
