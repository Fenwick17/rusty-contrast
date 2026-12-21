"""Draw the sets for "Gradient text from the image alone" in docs/DETECTOR-EVAL.md.

Usage: python3 gradient-cases.py <dev|held-out|steep-dev|steep-held-out|steep-final|large-held-out> <output folder>
Run from the repository root. Needs Pillow and NumPy.

`large-held-out` is the held-out set of "Typed gradients on large letters"
(docs/GRADIENT-TYPED-LARGE-DESIGN.md, section 5): a 1280 x 720 canvas, six letter
sizes, and each picture's true tallest letter with its size class in cases.json.
"""

import importlib.util
import json
import sys
from collections import deque
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

spec = importlib.util.spec_from_file_location(
    "variety", Path(__file__).with_name("text-variety-cases.py")
)
variety = importlib.util.module_from_spec(spec)
spec.loader.exec_module(variety)
rgb = variety.rgb

SETS = {
    "dev": {
        "words": "Summer sale",
        "first": "Summer",
        "quality": 85,
        "noise": 7,
        "dark": "#12343f",
        "photo": "#183540",
        "pale": "#d9dfe2",
        "fonts": variety.FONTS,
        "solid": "#ffffff",
        "subtle": ("#ffffff", "#d2d2d2"),
        "vertical": ("#ffdd00", "#ff9e00"),
        "sideways": ("#ffdd00", "#ff9e00"),
        "diagonal": ("#ffd200", "#ff7a6a"),
        "three": ("#ff8ad8", "#ffd200", "#5fe0ff"),
        "vanish": ("#ffffff", "#2b4a55"),
    },
    "held-out": {
        "words": "Magic hour",
        "first": "Magic",
        "quality": 75,
        "noise": 23,
        "dark": "#1b1430",
        "photo": "#2a1f38",
        "pale": "#e6dfd6",
        "fonts": {
            "bold-serif": "/usr/share/fonts/TTF/DejaVuSerif-Bold.ttf",
            "light": "/usr/share/fonts/TTF/OpenSans-Light.ttf",
            "heavy": "target/detector-eval/fonts/PassionOne-Regular.ttf",
            "script": "target/detector-eval/fonts/DancingScript.ttf",
            "mono": "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf",
        },
        "solid": "#fff4d6",
        "subtle": ("#e8f6ff", "#b9d4e6"),
        "vertical": ("#7df9c1", "#39c5f2"),
        "sideways": ("#ffb3c8", "#ffe27a"),
        "diagonal": ("#a8ff78", "#78ffd6"),
        "three": ("#ffb347", "#ff9ecb", "#b9a7ff"),
        "vanish": ("#ffe9b0", "#4a3a4a"),
    },
}
# The same pictures with strong gradients from top to bottom.
SETS["steep-dev"] = SETS["dev"] | {
    "words": "Weekend run",
    "first": "Weekend",
    "noise": 41,
    "steep": ("#ffffff", "#ff8a5c"),
    "rainbow": ("#fff36b", "#ff8ab0", "#8fd0ff"),
    "sink": ("#ffffff", "#2f5563"),
}
SETS["steep-held-out"] = SETS["held-out"] | {
    "words": "Night market",
    "first": "Night",
    "quality": 80,
    "noise": 59,
    "steep": ("#f4ff8a", "#2fd0a0"),
    "rainbow": ("#ffc1f0", "#ffb62e", "#7fe8ff"),
    "sink": ("#fff0c0", "#4d3b5c"),
}
SETS["large-held-out"] = {
    "words": "Deep dive",
    "first": "Deep",
    "quality": 70,
    "noise": 613,
    "size": (1280, 720),
    "caps": {"32": 32, "48": 48, "60": 60, "72": 72, "96": 96, "128": 128},
    "trap caps": ("72", "96", "128"),
    "dark": "#26170f",
    "photo": "#2e2219",
    "pale": "#e9e4f2",
    "fonts": {
        "mono": "/usr/share/fonts/TTF/Hack-Bold.ttf",
        "bold-serif": "/usr/share/fonts/noto/NotoSerif-Bold.ttf",
        "sans": "/usr/share/fonts/cantarell/Cantarell-VF.otf",
        # Recursive Sans Casual ExtraBlack is face 46 of the static collection.
        "heavy": (str(Path.home() / ".local/share/fonts/r/recursive_static_TTFs.ttc"), 46),
        "script": "target/detector-eval/fonts/KaushanScript-Regular.ttf",
    },
    "solid": "#f2ffe8",
    "subtle": ("#fff7ec", "#d9cbbd"),
    "vertical": ("#ffd166", "#ff5d8f"),
    "sideways": ("#9bf6ff", "#ffc6ff"),
    "diagonal": ("#caffbf", "#fdffb6"),
    "three": ("#ffadad", "#ffd6a5", "#a0c4ff"),
    "vanish": ("#fdffe0", "#4b3a2e"),
}
# Size classes of the true tallest letter, for H = 64 and 4 px either side.
H, NEAR = 64, 4
SETS["steep-final"] = SETS["held-out"] | {
    "words": "Fresh juice",
    "first": "Fresh",
    "quality": 88,
    "noise": 83,
    "dark": "#10261a",
    "photo": "#1d2f3f",
    "pale": "#dfe3d4",
    "fonts": {
        "sans": "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
        "condensed": "/usr/share/fonts/TTF/FiraSansCompressed-Bold.ttf",
        "serif": "/usr/share/fonts/liberation/LiberationSerif-Regular.ttf",
        "italic": "/usr/share/fonts/liberation/LiberationSans-BoldItalic.ttf",
        "wide": "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    },
    "solid": "#ffe1ec",
    "steep": ("#fffbe0", "#ff9a3d"),
    "rainbow": ("#c8ff6a", "#ffd94a", "#ff9fc4"),
    "sink": ("#e0ffd0", "#2c4a52"),
}


def gradient(stops, direction):
    """A fill function: evenly spaced colour stops along one direction."""

    def fill(height, width):
        across = np.linspace(0, 1, width)[None, :]
        down = np.linspace(0, 1, height)[:, None]
        t = {
            "down": np.broadcast_to(down, (height, width)),
            "across": np.broadcast_to(across, (height, width)),
            "diagonal": (across * width + down * height) / (width + height),
        }[direction]
        places = np.linspace(0, 1, len(stops))
        colours = np.array([rgb(stop) for stop in stops])
        bands = [np.interp(t, places, colours[:, channel]) for channel in range(3)]
        return np.round(np.stack(bands, -1)).astype(np.uint8)

    return fill


def tallest(mask):
    """Rows of the tallest 8-connected shape where coverage is at least one half."""
    solid = mask >= 0.5
    seen = np.zeros_like(solid)
    best = 0
    height, width = solid.shape
    for start in zip(*np.nonzero(solid)):
        if seen[start]:
            continue
        seen[start] = True
        queue, top, bottom = deque([start]), start[0], start[0]
        while queue:
            y, x = queue.popleft()
            top, bottom = min(top, y), max(bottom, y)
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    ny, nx = y + dy, x + dx
                    if 0 <= ny < height and 0 <= nx < width and solid[ny, nx] and not seen[ny, nx]:
                        seen[ny, nx] = True
                        queue.append((ny, nx))
        best = max(best, bottom + 1 - top)
    return int(best)


def size_class(px):
    return "small" if px < H - NEAR else "near" if px <= H + NEAR - 1 else "large"


def boxes(x, y, w, h, first_width):
    """The six boxes, as left, top, right, bottom."""
    extra = h // 2
    dx, dy = round(0.15 * w), round(0.15 * h)
    return {
        "neat": (x - 8, y - 8, x + w + 8, y + h + 8),
        "tight": (x, y, x + w, y + h),
        "cut": (x + w // 10, y + h // 10, x + w - w // 10, y + h - h // 10),
        "loose": (x - extra, y - extra, x + w + extra, y + h + extra),
        "shifted": (x - 8 + dx, y - 8 + dy, x + w + 8 + dx, y + h + 8 + dy),
        "word": (x - 8, y - 8, x + first_width + 8, y + h + 8),
    }


def truth(mask, colours, background, area, cap):
    """The correct result for a box.

    Background is compared with the nearest text inside the box, because a box
    round one word asks about that word. Text outside the box only keeps its own
    2 px edge from being counted as background.
    """
    x, y, w, h = area
    inside = np.s_[y : y + h, x : x + w]
    solid = mask > 0.5
    distance, fill = variety.spread(solid[inside], colours[inside])
    for dy in range(-2, 3):
        for dx in range(-2, 3):
            edge = np.roll(solid, (dy, dx), (0, 1))[inside]
            distance = np.where(edge, np.minimum(distance, 2), distance)
    a = variety.luminance(fill)
    b = variety.luminance(np.round(background[inside]))
    ratio = (np.maximum(a, b) + 0.05) / (np.minimum(a, b) + 0.05)
    result = {}
    for name, region in (
        ("box", distance > 2),
        ("near", (distance > 2) & (distance <= max(4, cap // 4))),
    ):
        failing = 100 * float((ratio[region] < 4.5).mean())
        result[name] = {
            "status": "fail" if failing > 5 else "pass",
            "failing_pct": round(failing, 2),
            "worst": round(float(ratio[region].min()), 2),
            "median": round(float(np.median(ratio[region])), 2),
        }
    return result


def main():
    chosen, out = SETS[sys.argv[1]], Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    variety.WORDS, variety.FONTS = chosen["words"], chosen["fonts"]
    variety.SIZE = SIZE = chosen.get("size", variety.SIZE)
    variety.CAPS = chosen.get("caps", variety.CAPS)
    measured = "caps" in chosen
    trap_caps = chosen.get("trap caps", ("large",))
    variety.FILLS = {
        "solid": gradient((chosen["solid"], chosen["solid"]), "across"),
        "subtle": gradient(chosen["subtle"], "across"),
        "vertical": gradient(chosen["vertical"], "down"),
        "sideways": gradient(chosen["sideways"], "across"),
        "diagonal": gradient(chosen["diagonal"], "diagonal"),
        "three": gradient(chosen["three"], "across"),
        "vanish": gradient(chosen["vanish"], "across"),
    }
    steep = "steep" in chosen
    if steep:
        for fill in ("steep", "rainbow", "sink"):
            variety.FILLS[fill] = gradient(chosen[fill], "down")
    noise = variety.texture(chosen["noise"])
    half = np.clip((np.arange(SIZE[0]) - SIZE[0] / 2) / 40, 0, 1)[None, :, None]
    photo = np.clip(rgb(chosen["photo"]) + 24 * noise, 0, 255)
    pale = np.clip(rgb(chosen["pale"]) + 22 * noise, 0, 255)
    places = {
        "dark": variety.flat(chosen["dark"]),
        "photo": photo,
        "pale": pale,
        "half": photo * (1 - half) + pale * half,
    }

    plan = []
    for font in chosen["fonts"]:
        for size in variety.CAPS:
            if steep:
                fills = ("solid", "steep", "rainbow")
                fading = "sink"
            else:
                fills = ("solid", "subtle", "vertical", "sideways", "diagonal", "three")
                fading = "vanish"
            for fill in fills:
                plan += [("readable", font, size, fill, place, None) for place in ("dark", "photo")]
            plan += [
                ("low", font, size, "steep" if steep else "vertical", "pale", None),
                ("low", font, size, "solid", "half", None),
                ("low", font, size, fading, "dark", None),
                ("low", font, size, fading, "photo", None),
            ]
        for size in trap_caps:
            for fill in ("solid", "steep" if steep else "vertical"):
                for trap in ("disc", "stripe", "lines", "patch", "glow"):
                    plan.append(("trap", font, size, fill, "photo", trap))

    entries = []
    tallest_of = {}
    for group, font, size, fill, place, trap in plan:
        cap = variety.CAPS[size]
        mask, colours, (x, y, w, h) = variety.draw_text(font, cap, fill, "level")
        if measured and (font, size) not in tallest_of:
            tallest_of[font, size] = tallest(mask[y : y + h, x : x + w])
        background = places[place].copy()
        if trap:
            # Close to the middle of the text's own colour.
            near = 0.94 * np.median(colours[mask > 0.5], axis=0)
            shape = Image.new("L", SIZE)
            draw = ImageDraw.Draw(shape)
            middle, centre = y + h // 2, x + w // 2
            # G1's shapes at 80 px; at other sizes every length times cap / 80.
            def k(length):
                return round(length * cap / 80)

            if trap == "disc":
                draw.ellipse((centre - k(90), middle - k(90), centre + k(90), middle + k(90)), fill=255)
            elif trap == "stripe":
                draw.rectangle((x + w // 8, middle - k(10), x + w - w // 8, middle + k(10)), fill=255)
            elif trap == "lines":
                for row in (-28, -10, 8, 26):
                    draw.rectangle((x + k(4), middle + k(row), x + w - k(5), middle + k(row) + k(3)), fill=255)
            elif trap == "patch":
                for left in (x + w // 6, x + w // 2, x + 3 * w // 4):
                    draw.rectangle((left, y + k(4), left + k(44), y + h - k(5)), fill=255)
            else:
                # The grow filter's size must be odd: the nearest odd size.
                grown = Image.fromarray((mask * 255).astype(np.uint8)).filter(
                    ImageFilter.MaxFilter(2 * round((k(17) - 1) / 2) + 1)
                )
                shape = grown.filter(ImageFilter.GaussianBlur(6 * cap / 80))
            cover = (np.asarray(shape, float) / 255)[..., None]
            background = background * (1 - cover) + near * cover
        alpha = mask[..., None]
        image = Image.fromarray(
            np.round(background * (1 - alpha) + colours * alpha).astype(np.uint8)
        )
        name = "-".join(filter(None, (group, font, size, fill, place, trap)))
        image.save(out / f"{name}.png")
        image.save(out / f"{name}.jpg", quality=chosen["quality"])
        font_size = next(
            s
            for s in range(10, 400)
            if (b := variety.truetype(chosen["fonts"][font], s).getbbox("S"))[3] - b[1] >= cap
        )
        face = variety.truetype(chosen["fonts"][font], font_size)
        first = face.getbbox(chosen["first"])
        places_for_box = boxes(x, y, w, h, first[2] - first[0])
        for box, (left, top, right, bottom) in places_for_box.items():
            left, top = max(0, left), max(0, top)
            right, bottom = min(SIZE[0], right), min(SIZE[1], bottom)
            area = (left, top, right - left, bottom - top)
            entries.append(
                {
                    "name": name,
                    "group": group,
                    "font": font,
                    "size": size,
                    "fill": fill,
                    "colour": chosen[fill] if isinstance(chosen[fill], str) else chosen[fill][0],
                    "background": place,
                    "trap": trap,
                    "box": box,
                    "area": area,
                    "truth": truth(mask, colours, background, area, cap),
                }
            )
            if measured:
                entries[-1]["tallest_px"] = tallest_of[font, size]
                entries[-1]["size_class"] = size_class(tallest_of[font, size])
    (out / "cases.json").write_text(json.dumps(entries, indent=1))
    print(len(plan), "pictures,", len(entries), "boxes")


main()
