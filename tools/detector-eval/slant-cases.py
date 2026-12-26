"""Draw the sets for "Turned boxes from Find text" in docs/DETECTOR-EVAL.md.

Usage: python3 slant-cases.py dev|held-out <output folder> [truth file]
Run from the repository root. Needs Pillow and NumPy. The truth comes from the way each
picture is drawn; no detector or checker is run. Pictures are never committed. Each one
also gets a map of its letter pixels (0 none, 1 first line, 2 second line), and the truth
file holds a fingerprint of both, so a later run can tell whether it has the same set.

Angles are clockwise on screen: 90 reads downwards.
"""

import csv
import hashlib
import importlib.util
import itertools
import math
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

spec = importlib.util.spec_from_file_location(
    "variety", Path(__file__).with_name("text-variety-cases.py")
)
variety = importlib.util.module_from_spec(spec)
spec.loader.exec_module(variety)
rgb, luminance = variety.rgb, variety.luminance

SIZE = (1280, 720)
# Letters are drawn this many times larger, turned, then averaged down.
FINE = 4
QUALITY = 85
STRONG, WEAK = 6.0, 3.5
SETS = {
    "dev": {
        "seed": 2512,
        "fonts": {
            "bold": "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
            "serif": "/usr/share/fonts/noto/NotoSerif-Regular.ttf",
            "script": "target/detector-eval/fonts/Pacifico-Regular.ttf",
        },
        "words": ("Autumn sale", "Garden show", "Harbour day", "Music night"),
        "short": ("I am", "to go", "a", "on"),
        "angles": (0, 3, -3, 7, -7, 15, -15, 30, -30, 45, -60, 90),
        "pair_angles": (7, -7, 15, -15, 30, -30),
        "short_angles": (15, -15, 30, -30),
        "edge_angles": (30, -30, 45, -60),
        # Text colours: on the dark water, then on the pale cloud.
        "strong": {"water": "#ffffff", "cloud": "#10233f"},
        "weak": {"water": "#74808c", "cloud": "#6f7a88"},
    },
    "held-out": {
        "seed": 2513,
        "fonts": {
            "bold": "/usr/share/fonts/TTF/FiraSans-Bold.ttf",
            "serif": "/usr/share/fonts/liberation/LiberationSerif-Regular.ttf",
            "script": "target/detector-eval/fonts/DancingScript.ttf",
        },
        "words": ("Spring fair", "Coffee shop", "Winter break", "Family trip"),
        "short": ("we go", "by me", "e", "or"),
        "angles": (0, 4, -4, 8, -8, 20, -20, 35, -35, 50, -70, -90),
        "pair_angles": (8, -8, 20, -20, 35, -35),
        "short_angles": (20, -20, 35, -35),
        "edge_angles": (35, -35, 50, -70),
        "strong": {"water": "#ffe9a8", "cloud": "#3a0f2a"},
        "weak": {"water": "#7f7a6e", "cloud": "#937a82"},
    },
}
HEIGHTS = (32, 72)
PLACES = ("water", "cloud")
# Clear space at the image edge, and the most that the box growth (1.2) can add, as a
# share of the line's height.
EDGE, GROWTH = 10, 0.6


def noise(seed, layers):
    """Smooth random light and dark from 0 to 1. A layer is (cells across, cells down, weight)."""
    random = np.random.default_rng(seed)
    total = np.zeros((SIZE[1], SIZE[0]))
    for across, down, weight in layers:
        small = Image.fromarray(random.integers(0, 256, (down, across), np.uint8))
        total += weight * np.asarray(small.resize(SIZE, Image.Resampling.BICUBIC), float)
    return ((total - total.min()) / (total.max() - total.min()))[..., None]


def background(place, seed):
    if place == "water":
        # Flat, wide ripples.
        t = noise(seed, ((5, 9, 1.0), (24, 90, 0.8), (80, 240, 0.4)))
        return np.round(rgb("#17323f") * (1 - t) + rgb("#2d5262") * t)
    t = noise(seed + 1, ((5, 4, 1.0), (14, 9, 0.6), (40, 24, 0.3), (160, 90, 0.1)))
    return np.round(rgb("#b7c5d3") * (1 - t) + rgb("#dfe5ea") * t)


def font_for(path, height):
    """The font, FINE times too large, whose capital H is nearest to `height`."""
    def off(size):
        _, top, _, bottom = ImageFont.truetype(path, size).getbbox("H")
        return abs(bottom - top - FINE * height)

    size = min(range(FINE * height, 3 * FINE * height), key=off)
    return ImageFont.truetype(path, size)


def ink(font, words):
    """The words, level and cut to their letters."""
    left, top, right, bottom = font.getbbox(words)
    image = Image.new("L", (right - left + 40, bottom - top + 40))
    ImageDraw.Draw(image).text((20 - left, 20 - top), words, font=font, fill=255)
    return image.crop(image.getbbox())


def turned(level, centre, angle):
    """How much of each image pixel the letters cover, turned about their middle."""
    c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
    x, y = centre[0] * FINE, centre[1] * FINE
    u, v = level.width / 2, level.height / 2
    back = (c, s, u - c * x - s * y, -s, c, v + s * x - c * y)
    size = (SIZE[0] * FINE, SIZE[1] * FINE)
    fine = level.transform(size, Image.Transform.AFFINE, back, Image.Resampling.BICUBIC)
    return np.asarray(fine, float).reshape(SIZE[1], FINE, SIZE[0], FINE).mean((1, 3)) / 255


def reach(width, height, angle):
    """Half the width and half the height of the upright bounds of a turned box."""
    c, s = abs(math.cos(math.radians(angle))), abs(math.sin(math.radians(angle)))
    return (width * c + height * s) / 2, (width * s + height * c) / 2


def plan(chosen):
    """One dictionary for each picture, with nothing drawn yet."""
    fonts, words = tuple(chosen["fonts"]), chosen["words"]
    jobs = []

    def add(group, font, height, angles, place, strong, texts, extra=""):
        jobs.append(
            {
                "group": group, "font": font, "height": height, "angles": angles, "place": place,
                "strong": strong, "texts": texts, "extra": extra, "seed": (chosen["seed"], len(jobs)),
            }
        )

    for (f, font), (h, height), (a, angle), c in itertools.product(
        enumerate(fonts), enumerate(HEIGHTS), enumerate(chosen["angles"]), (0, 1)
    ):
        place = PLACES[(f + h + a + c) % 2]
        add("one", font, height, (angle,), place, c == 0, (words[(f + 2 * h + a + c) % 4],))
    for (f, font), (h, height), (a, angle) in itertools.product(
        enumerate(fonts[:2]), enumerate(HEIGHTS), enumerate(chosen["pair_angles"])
    ):
        texts = words[(a + h) % 4], words[(a + h + 1) % 4]
        place, strong = PLACES[(f + h + a) % 2], (f + a // 2) % 2 == 0
        add("parallel", font, height, (angle, angle), place, strong, texts)
    for (h, height), (a, angle) in itertools.product(
        enumerate(HEIGHTS), enumerate(chosen["pair_angles"])
    ):
        texts = words[(a + h) % 4], words[(a + h + 2) % 4]
        place, strong = PLACES[(h + a) % 2], (h + a // 2) % 2 == 0
        add("different", fonts[(h + a) % 3], height, (0, angle), place, strong, texts)
    for i in range(4):
        font, place, strong = fonts[i % 2], PLACES[i % 2], i < 2
        kind = ("arch", "half-arch")[i // 2]
        add("arch", font, HEIGHTS[i % 2], ("",), place, strong, (words[i],), kind)
        angle = (chosen["short_angles"][i],)
        add("short", font, HEIGHTS[i % 2], angle, place, strong, (chosen["short"][i],))
        add("edge", font, 72, (chosen["edge_angles"][i],), place, strong, (words[i],))
    return jobs


def fits(centre, width, height):
    """Whether the box, grown as the detector grows it, fits in the image before the turn."""
    room = GROWTH * height
    return (
        width / 2 + room <= centre[0] <= SIZE[0] - width / 2 - room
        and height / 2 + room <= centre[1] <= SIZE[1] - height / 2 - room
    )


def place_lines(job, random, boxes, size):
    """The middle of each line. `boxes` are the level widths and heights of the letters."""
    angles = job["angles"]
    for _ in range(20000):
        first = [random.uniform(0, SIZE[0]), random.uniform(0, SIZE[1])]
        spans = [reach(*box, angle) for box, angle in zip(boxes, angles)]
        if job["group"] == "edge":
            left = job["seed"][1] % 2 == 0
            first[0] = spans[0][0] + EDGE if left else SIZE[0] - spans[0][0] - EDGE
        centres = [first]
        if job["group"] == "parallel":
            # The second line starts under the first, 1.3 font sizes further down.
            t = math.radians(angles[0])
            along, down = (boxes[1][0] - boxes[0][0]) / 2, 1.3 * size
            centres.append(
                [
                    first[0] + along * math.cos(t) - down * math.sin(t),
                    first[1] + along * math.sin(t) + down * math.cos(t),
                ]
            )
        elif job["group"] == "different":
            centres.append([random.uniform(0, SIZE[0]), random.uniform(0, SIZE[1])])
            apart = [abs(p - q) for p, q in zip(*centres)]
            if all(apart[i] < spans[0][i] + spans[1][i] + EDGE for i in (0, 1)):
                continue
        inside = all(
            span[i] + EDGE - 0.01 <= centre[i] <= SIZE[i] - span[i] - EDGE + 0.01
            for centre, span in zip(centres, spans)
            for i in (0, 1)
        )
        wanted = job["group"] != "edge"
        if inside and all(fits(c, *box) == wanted for c, box in zip(centres, boxes)):
            return centres
    raise SystemExit(f"no room for {job}")


def draw_arch(font, words, kind, random):
    """Letters along a circle: a shallow arch, or its rising half."""
    advance = [font.getlength(words[: i + 1]) / FINE for i in range(len(words))]
    length = advance[-1]
    span = 60 if kind == "arch" else 45
    first = -span / 2 if kind == "arch" else -span
    radius = length / math.radians(span)
    ascent, descent = font.getmetrics()
    top = random.uniform(120, 200)
    middle = SIZE[0] / 2 if kind == "arch" else SIZE[0] / 2 + length / 2, top + radius
    total = np.zeros((SIZE[1], SIZE[0]))
    for i, letter in enumerate(words):
        start = advance[i - 1] if i else 0
        angle = first + span * (start + advance[i]) / 2 / length
        cell = Image.new("L", (round((advance[i] - start) * FINE) + 200, ascent + descent))
        ImageDraw.Draw(cell).text((100, 0), letter, font=font, fill=255)
        # The middle of the cell sits just above the baseline.
        away = radius + (ascent - cell.height / 2) / FINE
        t = math.radians(angle)
        centre = middle[0] + away * math.sin(t), middle[1] - away * math.cos(t)
        total = np.maximum(total, turned(cell, centre, angle))
    return total


def fingerprint(data):
    return hashlib.sha256(data).hexdigest()[:16]


def draw_one(args):
    chosen, out, number, job = args
    random = np.random.default_rng(job["seed"])
    font = font_for(chosen["fonts"][job["font"]], job["height"])
    if job["group"] == "arch":
        covers = [draw_arch(font, job["texts"][0], job["extra"], random)]
        centres, boxes = [("", "")], [("", "")]
    else:
        level = [ink(font, words) for words in job["texts"]]
        boxes = [(image.width / FINE, image.height / FINE) for image in level]
        centres = place_lines(job, random, boxes, font.size / FINE)
        covers = [turned(*line) for line in zip(level, centres, job["angles"])]

    assert len(covers) == 1 or not ((covers[0] > 0) & (covers[1] > 0)).any(), job
    cover = np.maximum.reduce(covers)
    assert not (cover[0].any() or cover[-1].any() or cover[:, 0].any() or cover[:, -1].any()), job
    letters = np.zeros(cover.shape, np.uint8)
    for line, part in enumerate(covers, 1):
        letters[part >= 0.5] = line

    colour = chosen["strong" if job["strong"] else "weak"][job["place"]]
    behind = background(job["place"], chosen["seed"])
    a, b = luminance(rgb(colour)), luminance(behind)
    ratio = (np.maximum(a, b) + 0.05) / (np.minimum(a, b) + 0.05)
    assert ratio.min() >= STRONG if job["strong"] else ratio.max() <= WEAK, (job, ratio.min(), ratio.max())

    slant = "" if job["group"] == "arch" else str(job["angles"][-1]).replace("-", "m")
    contrast = "strong" if job["strong"] else "weak"
    parts = f"{number:03}", job["group"], job["font"], str(job["height"]), slant, job["extra"], contrast
    name = "-".join(filter(None, parts))
    alpha = cover[..., None]
    picture = np.round(behind * (1 - alpha) + rgb(colour) * alpha).astype(np.uint8)
    file = out / f"{name}.jpg"
    Image.fromarray(picture).save(file, quality=QUALITY)
    Image.fromarray(letters).save(out / f"{name}.letters.png")

    records = []
    for line, (words, angle, centre, box) in enumerate(
        zip(job["texts"], job["angles"], centres, boxes), 1
    ):
        rows, columns = np.nonzero(letters == line)
        records.append(
            {
                "name": name,
                "group": job["group"],
                "judged": "yes" if job["group"] in ("one", "parallel", "different") else "no",
                "line": line,
                "words": words,
                "font": job["font"],
                "height": job["height"],
                "angle": angle,
                "place": job["place"],
                "contrast": contrast,
                "colour": colour,
                "lowest_ratio": round(float(ratio.min()), 3),
                "highest_ratio": round(float(ratio.max()), 3),
                "verdict": "pass" if job["strong"] else "fail",
                "letter_pixels": rows.size,
                # The turned box round the letters: its middle, length and height.
                "centre_x": centre[0] and round(centre[0], 2),
                "centre_y": centre[1] and round(centre[1], 2),
                "length": box[0],
                "tall": box[1],
                "fits": "" if job["group"] == "arch" else "yes" if fits(centre, *box) else "no",
                "left": columns.min(),
                "top": rows.min(),
                "right": columns.max() + 1,
                "bottom": rows.max() + 1,
                "letters_sha": fingerprint(letters.tobytes()),
                "picture_sha": fingerprint(file.read_bytes()),
            }
        )
    return records


def main():
    chosen, out = SETS[sys.argv[1]], Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    for place in PLACES:
        image = Image.fromarray(background(place, chosen["seed"]).astype(np.uint8))
        image.save(out / f"background-{place}.png")
    jobs = [(chosen, out, number, job) for number, job in enumerate(plan(chosen), 1)]
    with ProcessPoolExecutor() as pool:
        pictures = list(pool.map(draw_one, jobs))
    records = [record for picture in pictures for record in picture]
    if len(sys.argv) > 3:
        with open(sys.argv[3], "w", newline="") as file:
            table = csv.DictWriter(file, records[0], lineterminator="\n")
            table.writeheader()
            table.writerows(records)
    print(len(pictures), "pictures,", len(records), "lines")
    firsts = [picture[0] for picture in pictures]
    for keys in (("group",), ("group", "font"), ("group", "height"), ("group", "contrast"), ("group", "place"), ("place", "contrast")):
        print("/".join(keys), dict(Counter(" ".join(str(p[k]) for k in keys) for p in firsts)))
    lines = Counter(r["angle"] for r in records if r["judged"] == "yes")
    print("judged lines by angle", dict(lines))


if __name__ == "__main__":
    main()
