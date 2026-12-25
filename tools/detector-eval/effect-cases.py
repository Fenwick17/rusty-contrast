"""Draw the sets for "Text with an outline, shadow or glow" in docs/DETECTOR-EVAL.md.

Usage: python3 effect-cases.py <dev|held-out> <photo folder> <output folder | -> [truth file]
Run from the repository root. Needs Pillow and NumPy. With "-" no picture is saved.
The truth is worked out from the layers of each picture; no checker is run. The photos
and the pictures are never committed.
"""

import csv
import importlib.util
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont


def script(name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(f"{name}.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


shadow = script("shadow-cases")
sky, variety, rgb, SIZE = shadow.sky, shadow.variety, shadow.rgb, shadow.SIZE

SETS = {
    "dev": {
        "words": ("Bread",),
        "fonts": {
            "bold": "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
            "regular": "/usr/share/fonts/TTF/FiraSans-Regular.ttf",
            "serif": "/usr/share/fonts/noto/NotoSerif-Regular.ttf",
            "heavy": "/usr/share/fonts/noto/NotoSans-Black.ttf",
        },
        # Dark backgrounds first.
        "places": ("night", "water", "building", "clouds"),
        "photos": {"night": "cityscape-night.jpg", "building": "building-bright.jpg"},
        "light": ("#ffffff", "#fff3c4"),
        "dark": ("#000000", "#1a1030"),
        "light_effect": ("#ffffff", "#fff8e0"),
        "dark_effect": ("#000000", "#101828"),
        "pale_glow": ("#d8d8d8", "#ecdcb0"),
        # Where a shadow falls: right and down.
        "directions": ((1, 1),),
        "quality": 85,
        "seed": 1224,
    },
    "held-out": {
        "words": ("Little", "Milk", "Harvest", "Animal"),
        "fonts": {
            "bold": "/usr/share/fonts/TTF/OpenSans-ExtraBold.ttf",
            "regular": "/usr/share/fonts/cantarell/Cantarell-VF.otf",
            "serif": "/usr/share/fonts/liberation/LiberationSerif-Regular.ttf",
            "heavy": "target/detector-eval/fonts/PassionOne-Regular.ttf",
        },
        "places": ("purple", "water", "snow", "clouds"),
        "photos": {"purple": "city-purple.jpg", "snow": "snow-bright.jpg"},
        "light": ("#f4f9ff", "#ffe27a"),
        "dark": ("#0a1f3c", "#3a0d0d"),
        "light_effect": ("#f2f2f2", "#e8f4ff"),
        "dark_effect": ("#141414", "#2b0f2e"),
        "pale_glow": ("#cfdde6", "#e6c8d2"),
        "directions": ((-1, 1), (-1, -1), (1, -1)),
        "quality": 75,
        "seed": 5021,
    },
}
HEIGHTS = (28, 48, 96)
WATER_SHADE = 0.4
CASES = (
    "dark-outline",
    "light-outline",
    "shadow",
    "glow",
    "thin-outline",
    "thick-outline",
    "rescue",
    "background-colour",
)
# The strength of a shadow or glow, and the checker's own numbers.
STRENGTH, NEEDED, MAX_FAILING = 0.8, 4.5, 5
# A picture with a share between these is too near the limit to judge.
NEAR_LIMIT = (2, 12)
PALE_PICTURE, PALE_TEXT = 0.30, 0.50
# At least 98% of the generated water is darker, and of the clouds is paler, than this.
DARK_WATER, PALE_CLOUDS = 0.10, 0.25
TRIES = 20000


def dilate(mask, radius):
    """The highest value within `radius` pixels; a diagonal step counts as one."""
    for axis in (0, 1):
        # Windows that double in width give the same answer as one step at a time.
        wide = np.roll(mask, -radius, axis)
        reach, whole = 1, 2 * radius + 1
        while reach < whole:
            step = min(reach, whole - reach)
            wide = np.maximum(wide, np.roll(wide, step, axis))
            reach += step
        mask = wide
    return mask


def lettering(path, height, word):
    """The font whose tallest letter covers exactly `height` rows of pixels."""

    def tallest(font):
        rows = []
        for letter in set(word):
            image = Image.new("L", (300, 300))
            ImageDraw.Draw(image).text((100, 100), letter, font=font, fill=255)
            _, top, _, bottom = image.getbbox()
            rows.append(bottom - top)
        return max(rows)

    for size in range(32 * height, 64 * height):
        font = ImageFont.truetype(path, size / 32)
        if tallest(font) == height:
            return font
    raise SystemExit(f"no size of {path} gives {height} px")


def ratios(colour, pixels):
    a, b = variety.luminance(colour), variety.luminance(pixels)
    return (np.maximum(a, b) + 0.05) / (np.minimum(a, b) + 0.05)


def failing(values):
    return 100 * float((values < NEEDED).mean()) if values.size else 0.0


def plan(chosen):
    """One dictionary for each picture, with nothing drawn yet."""
    places = chosen["places"]
    jobs = []
    for c, case in enumerate(CASES + ("wide",)):
        for f, font in enumerate(chosen["fonts"]):
            for h, height in enumerate(HEIGHTS):
                for p, place in enumerate(places):
                    dark, half = p < 2, (f // 2 + h + p) % 2
                    strong = (f + h + p) % 2 == 0
                    if case == "rescue":
                        strong = False
                    light = {"dark-outline": True, "light-outline": False}.get(
                        case, strong == dark
                    )
                    third = ("outline", "shadow", "glow")[(f + h + p) % 3]
                    kind = {
                        "shadow": "shadow",
                        "glow": "glow",
                        "rescue": third,
                        "wide": third,
                        "background-colour": ("outline", "glow")[half],
                    }.get(case, "outline")
                    width = {
                        "thin-outline": 1 + half,
                        "thick-outline": round(0.12 * height),
                        "wide": round(0.5 * height),
                    }.get(case, round(0.08 * height))
                    tint = (f // 2 + h + c) % 2
                    # Each word once per font and per place, for each case and height.
                    word = (f ^ (0, 2, 3, 1)[p]) + h + c
                    direction = chosen["directions"][(f + 2 * h + c) % len(chosen["directions"])]
                    jobs.append(
                        {
                            "case": case,
                            "font": font,
                            "height": height,
                            "place": place,
                            "strong": light == dark,
                            "light": light,
                            "kind": kind,
                            "width": width if kind == "outline" else None,
                            "colour": chosen["light" if light else "dark"][tint],
                            "effect": chosen["dark_effect" if light else "light_effect"][
                                (f + c) % 2
                            ],
                            "trap": None,
                            "word": chosen["words"][word % len(chosen["words"])],
                            "direction": direction,
                        }
                    )

    random = np.random.default_rng(chosen["seed"])

    def trap(name, count, allowed):
        """Turn `count` pictures into traps, spread over fonts, heights and places."""
        used = Counter()
        for _ in range(count):
            free = [job for job in jobs if not job["trap"] and allowed(job)]
            keys = [[(k, job[k]) for k in ("font", "height", "place")] for job in free]
            scores = [sum(used[key] for key in each) + random.random() / 2 for each in keys]
            best = int(np.argmin(scores))
            free[best]["trap"] = name
            used.update(keys[best])

    for case in ("dark-outline", "light-outline", "thin-outline", "thick-outline"):
        trap("fill-coloured-background", 4, lambda j, c=case: j["case"] == c and not j["strong"])
    for strong in (True, False):
        trap(
            "pale-glow",
            8,
            lambda j, s=strong: j["case"] == "glow" and j["light"] and j["strong"] == s,
        )
    pale = lambda j: j["light"] and j["kind"] == "shadow" and j["place"] in places[2:]
    trap("one-sided-shadow", 12, lambda j: j["case"] == "shadow" and pale(j))
    trap("one-sided-shadow", 4, lambda j: j["case"] == "rescue" and pale(j))
    for number, job in enumerate(jobs):
        job["number"] = number
        if job["trap"] == "pale-glow":
            job["effect"] = chosen["pale_glow"][number // 4 % 2]
            assert variety.luminance(rgb(job["colour"])) >= PALE_TEXT
            assert variety.luminance(rgb(job["effect"])) >= PALE_TEXT
    return jobs


def coverage(job, ink):
    """How strongly the effect covers each pixel, and its shift and blur in pixels."""
    if job["kind"] == "outline":
        return dilate(ink, job["width"]) / 255, 0, 0.0
    wide = job["case"] == "wide"
    # A wide shadow or glow reaches 0.5 of the height: its step plus two blurs.
    if job["kind"] == "shadow":
        right, down = job["direction"]
        step, blur = round((0.42 if wide else 0.06) * job["height"]), 0.04
        shape = np.roll(ink, (step * down, step * right), (0, 1))
    else:
        step = round((0.25 if wide else 0.06) * job["height"])
        shape, blur = dilate(ink, step), (0.125 if wide else 0.06)
    blur *= job["height"]
    soft = Image.fromarray(shape).filter(ImageFilter.GaussianBlur(blur))
    return STRENGTH * np.asarray(soft, float) / 255, step, round(blur, 2)


def draw_one(task):
    chosen, photos, out, job = task
    seed, word = chosen["seed"], job["word"]
    random = np.random.default_rng((seed, job["number"]))
    font = lettering(chosen["fonts"][job["font"]], job["height"], word)
    left, top, right, bottom = font.getbbox(word)
    clear = round(0.6 * job["height"]) + 12
    place, colour = job["place"], rgb(job["colour"])

    if place in chosen["photos"]:
        source = np.asarray(Image.open(photos / chosen["photos"][place]).convert("RGB"), float)
    elif place == "water":
        source = WATER_SHADE * shadow.water(seed + job["number"])
    else:
        source = sky.drawn_clouds(seed + 2 * job["number"])
    source = np.round(source)
    light = variety.luminance(source)
    if place == "water":
        assert np.percentile(light, 98) <= DARK_WATER
    if place == "clouds":
        assert np.percentile(light, 2) >= PALE_CLOUDS

    # The letters and the pixels the truth counts, in a window just large enough.
    window = Image.new("L", (right - left + 2 * clear, bottom - top + 2 * clear))
    ImageDraw.Draw(window).text((clear - left, clear - top), word, font=font, fill=255)
    reach = round(0.25 * job["height"]) + 3
    small = np.asarray(window)
    counted = (dilate(small, reach) > 0) & (small == 0)
    fits = ratios(colour, source) < NEEDED
    high, wide = small.shape
    for _ in range(TRIES):
        y = int(random.integers(source.shape[0] - high + 1))
        x = int(random.integers(source.shape[1] - wide + 1))
        part = (slice(y, y + high), slice(x, x + wide))
        share = 100 * fits[part][counted].mean()
        if not (share <= NEAR_LIMIT[0] if job["strong"] else share > NEAR_LIMIT[1]):
            continue
        if job["trap"] != "one-sided-shadow" or np.median(light[part][counted]) >= PALE_PICTURE:
            break
    else:
        raise SystemExit(f"no place for picture {job}")

    crop_x = int(np.clip(x + wide // 2 - SIZE[0] // 2, 0, source.shape[1] - SIZE[0]))
    crop_y = int(np.clip(y + high // 2 - SIZE[1] // 2, 0, source.shape[0] - SIZE[1]))
    picture = source[crop_y : crop_y + SIZE[1], crop_x : crop_x + SIZE[0]]
    ink = np.zeros((SIZE[1], SIZE[0]), np.uint8)
    ink[y - crop_y : y - crop_y + high, x - crop_x : x - crop_x + wide] = small
    letters = ink > 0
    around = (dilate(ink, reach) > 0) & ~letters

    # The background's own colour, for the pictures that need it.
    middle = np.round(np.median(picture[around], axis=0))
    own = "#" + "".join(f"{int(value):02x}" for value in middle)
    if job["trap"] == "fill-coloured-background":
        job["colour"], colour = own, middle
    if job["case"] == "background-colour":
        job["effect"] = own

    alpha, shift, blur = coverage(job, ink)
    drawn = np.round(shadow.blend(picture, job["effect"], alpha))
    finished = np.round(shadow.blend(drawn, job["colour"], ink / 255))
    covered = around & (alpha >= 0.5)
    if not covered.any():
        raise SystemExit(f"the effect never covers half of a pixel: {job}")

    s1 = failing(ratios(colour, picture[around]))
    s2 = failing(ratios(colour, finished[covered]))
    s3 = failing(ratios(colour, finished[around]))
    # The effect's own colour, not the drawn pixel (Adam's decision, 2026-12-24).
    s4 = failing(ratios(rgb(job["effect"]), picture[covered]))
    other = failing(ratios(drawn[covered], picture[covered]))

    def answer(s4):
        if max(s1, s2, s3) <= MAX_FAILING:
            return "pass"
        return "fail" if min(s1, s2, s4) > MAX_FAILING else "cant_confirm"

    near = any(NEAR_LIMIT[0] < share < NEAR_LIMIT[1] for share in (s1, s2, s3))
    if job["case"] == "wide":
        group = "wide"
    else:
        group = "near-limit" if near else "main"

    def ring(distance):
        inner = dilate(ink, distance - 1) > 0
        values = ratios(colour, finished[(dilate(ink, distance) > 0) & ~inner])
        return round(float(np.median(values)), 4), round(failing(values), 4)

    rows, columns = np.nonzero(letters.any(1))[0], np.nonzero(letters.any(0))[0]
    x0, y0, x1, y1 = columns[0], rows[0], columns[-1] + 1, rows[-1] + 1
    more, down = (y1 - y0) // 4, round(0.15 * (y1 - y0))
    boxes = {
        "neat": (x0 - 4, y0 - 4, x1 + 4, y1 + 4),
        "grown": (x0 - more, y0 - more, x1 + more, y1 + more),
        "moved": (x0 - 4, y0 - 4 + down, x1 + 4, y1 + 4 + down),
    }
    name = "-".join((job["case"], job["font"], str(job["height"]), place))
    if out:
        image = Image.fromarray(finished.astype(np.uint8))
        image.save(out / f"{name}.png")
        image.save(out / f"{name}.jpg", quality=chosen["quality"])

    record = {
        "name": name,
        "group": group,
        "case": job["case"],
        "font": job["font"],
        "height": job["height"],
        "place": place,
        "crop": f"{crop_x} {crop_y}" if place in chosen["photos"] else "",
        "contrast": "strong" if job["strong"] else "weak",
        "trap": job["trap"] or "",
        "colour": job["colour"],
        "effect": job["kind"],
        "effect_colour": job["effect"],
        "width": job["width"] or "",
        "shift": shift,
        "blur": blur,
        "s1": round(s1, 4),
        "s2": round(s2, 4),
        "s3": round(s3, 4),
        "s4": round(s4, 4),
        "ring_3_ratio": ring(3)[0],
        "ring_3_failing": ring(3)[1],
        "last_ring": reach,
        "last_ring_ratio": ring(reach)[0],
        "last_ring_failing": ring(reach)[1],
        "answer": answer(s4),
    }
    if len(chosen["words"]) > 1:
        record |= {"word": word}
    if len(chosen["directions"]) > 1:
        record |= {"direction": "{} {}".format(*job["direction"]) if job["kind"] == "shadow" else ""}
    records = []
    for box, (l, t, r, b) in boxes.items():
        assert l >= 0 and t >= 0 and r <= SIZE[0] and b <= SIZE[1]
        for kind in ("png", "jpg"):
            records.append(
                record | {"format": kind, "box": box, "x": l, "y": t, "w": r - l, "h": b - t}
            )
    return records, answer(s4) != answer(other)


def main():
    chosen, photos = SETS[sys.argv[1]], Path(sys.argv[2])
    out = None if sys.argv[3] == "-" else Path(sys.argv[3])
    if out:
        out.mkdir(parents=True, exist_ok=True)
    with ProcessPoolExecutor() as pool:
        results = list(pool.map(draw_one, [(chosen, photos, out, job) for job in plan(chosen)]))
    records = [record for part, _ in results for record in part]
    pictures = [part[0] for part, _ in results]
    if len(sys.argv) > 4:
        with open(sys.argv[4], "w", newline="") as file:
            table = csv.DictWriter(file, records[0], lineterminator="\n")
            table.writeheader()
            table.writerows(records)
    print(len(pictures), "pictures,", len(records), "checks")
    for keys in (("group", "answer"), ("case", "contrast"), ("trap",), ("case", "group", "answer")):
        counts = Counter(" ".join(str(picture[key]) for key in keys) for picture in pictures)
        print("/".join(keys), dict(sorted(counts.items())))
    print("answers that depend on how S4 is read:", sum(differs for _, differs in results))


if __name__ == "__main__":
    main()
