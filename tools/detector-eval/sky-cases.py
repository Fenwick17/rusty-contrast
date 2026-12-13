"""Draw the sets for "Sky read as text" in docs/DETECTOR-EVAL.md.

Usage: python3 sky-cases.py <dev|held-out> <output folder>
Run from the repository root. Needs Pillow and NumPy.
"""

import importlib.util
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

spec = importlib.util.spec_from_file_location(
    "variety", Path(__file__).with_name("text-variety-cases.py")
)
variety = importlib.util.module_from_spec(spec)
spec.loader.exec_module(variety)
rgb, SIZE = variety.rgb, variety.SIZE

SETS = {
    "dev": {
        "words": "Big sky",
        "fonts": variety.FONTS,
        "colours": ("#000000", "#1c2b55", "#6b0f1a", "#ffffff", "#ffe14d"),
        "middles": (200, 330),
        "seed": 211,
        "quality": 85,
        "mirrored": False,
    },
    "held-out": {
        "words": "Fly high",
        "fonts": {
            "bold-serif": "/usr/share/fonts/TTF/DejaVuSerif-Bold.ttf",
            "light": "/usr/share/fonts/TTF/OpenSans-Light.ttf",
            "heavy": "target/detector-eval/fonts/PassionOne-Regular.ttf",
            "script": "target/detector-eval/fonts/DancingScript.ttf",
            "italic": "/usr/share/fonts/liberation/LiberationSans-BoldItalic.ttf",
        },
        "colours": ("#0a0a0a", "#12381f", "#3d1452", "#fff8e7", "#b8ffea"),
        "middles": (230, 290),
        "seed": 307,
        "quality": 75,
        "mirrored": True,
    },
}
CAPS = {"huge": 110, "large": 60, "small": 24}


def real_sky(mirrored):
    photo = Image.open("tests/corpus/real/photo-text-cyan.jpg").convert("RGB")
    clear = np.asarray(photo, float)[110 : 110 + SIZE[1], :700]
    both = np.concatenate([clear, clear[:, ::-1]], 1)
    return both[:, -SIZE[0] :] if mirrored else both[:, : SIZE[0]]


def drawn_clouds(seed):
    """Pale clouds with fairly clear edges on a blue sky."""
    noise = variety.texture(seed)[..., 0]
    cover = np.clip((noise - 0.05) / 0.12, 0, 1)
    soft = Image.fromarray((cover * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(2))
    cover = (np.asarray(soft, float) / 255)[..., None]
    down = np.linspace(0, 1, SIZE[1])[:, None, None]
    sky = rgb("#5f93c4") * (1 - down) + rgb("#9cc3de") * down
    shade = 14 * variety.texture(seed + 1)
    return np.clip(sky * (1 - cover) + (rgb("#d3dbe4") + shade) * cover, 0, 255)


def draw(words, path, cap, middle):
    size = next(
        size
        for size in range(10, 400)
        if (b := ImageFont.truetype(path, size).getbbox("S"))[3] - b[1] >= cap
    )
    font = ImageFont.truetype(path, size)
    left, top, right, bottom = font.getbbox(words)
    image = Image.new("L", SIZE)
    at = ((SIZE[0] - right - left) // 2, middle - (top + bottom) // 2)
    ImageDraw.Draw(image).text(at, words, font=font, fill=255)
    return np.asarray(image, float) / 255, image.getbbox()


def failing_share(cover, colour, background, area):
    left, top, right, bottom = area
    near = np.zeros(cover.shape, bool)
    for dy in range(-2, 3):
        for dx in range(-2, 3):
            near |= np.roll(cover > 0, (dy, dx), (0, 1))
    behind = background[top:bottom, left:right][~near[top:bottom, left:right]]
    a, b = variety.luminance(rgb(colour)), variety.luminance(np.round(behind))
    ratio = (np.maximum(a, b) + 0.05) / (np.minimum(a, b) + 0.05)
    return 100 * float((ratio < 4.5).mean())


def main():
    chosen, out = SETS[sys.argv[1]], Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    places = {"photo": real_sky(chosen["mirrored"]), "drawn": drawn_clouds(chosen["seed"])}
    entries, pictures, unsure = [], 0, 0
    for font_name, path in chosen["fonts"].items():
        for size, cap in CAPS.items():
            for middle in chosen["middles"]:
                cover, (left, top, right, bottom) = draw(chosen["words"], path, cap, middle)
                width, height = right - left, bottom - top
                dx, dy, more = round(0.15 * width), round(0.15 * height), height // 4
                areas = {
                    "neat": (left - 8, top - 8, right + 8, bottom + 8),
                    "grown": (left - more, top - more, right + more, bottom + more),
                    "moved": (left - 8 + dx, top - 8 + dy, right + 8 + dx, bottom + 8 + dy),
                    "tight": (left, top, right, bottom),
                }
                for colour in chosen["colours"]:
                    for place, background in places.items():
                        alpha = cover[..., None]
                        image = np.round(background * (1 - alpha) + rgb(colour) * alpha)
                        image = Image.fromarray(image.astype(np.uint8))
                        name = "-".join((font_name, size, str(middle), colour[1:], place))
                        image.save(out / f"{name}.png")
                        image.save(out / f"{name}.jpg", quality=chosen["quality"])
                        pictures += 1
                        for kind, area in areas.items():
                            l, t = max(0, area[0]), max(0, area[1])
                            r, b = min(SIZE[0], area[2]), min(SIZE[1], area[3])
                            failing = failing_share(cover, colour, background, (l, t, r, b))
                            if 2 <= failing <= 12:
                                unsure += 1
                                continue
                            status = "fail" if failing > 5 else "pass"
                            entries.append(
                                {
                                    "name": name,
                                    "group": place,
                                    "font": font_name,
                                    "size": size,
                                    "fill": colour,
                                    "colour": colour,
                                    "box": kind,
                                    "area": (l, t, r - l, b - t),
                                    "truth": {"box": {"status": status}},
                                }
                            )
    (out / "cases.json").write_text(json.dumps(entries, indent=1))
    print(pictures, "pictures,", len(entries), "boxes,", unsure, "left out as too close")


if __name__ == "__main__":
    main()
