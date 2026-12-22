"""Draw the "Text variety" test set described in docs/DETECTOR-EVAL.md.

Usage: python3 text-variety-cases.py <output folder>
Needs Pillow and NumPy. For each case it writes a PNG, a quality 85 JPEG and a
mask of the true text pixels. cases.json holds the correct result for each case,
worked out from the colours that were drawn, never from Contrasty itself.
"""

import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

SIZE = (960, 540)
WORDS = "Summer sale"
PAD = 8
FONTS = {
    "bold": "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
    "light": "/usr/share/fonts/TTF/FiraSans-Light.ttf",
    "serif": "/usr/share/fonts/noto/NotoSerifDisplay-Regular.ttf",
    "script": "target/detector-eval/fonts/Pacifico-Regular.ttf",
    "comic": "/usr/share/fonts/Bangers-Regular.ttf",
}
if not Path(FONTS["comic"]).exists():
    FONTS["comic"] = "/usr/local/share/fonts/Bangers-Regular.ttf"
CAPS = {"large": 80, "small": 20}
# Start colour, end colour, vertical. Sunset runs top to bottom.
FILLS = {
    "white": ("#ffffff", "#ffffff", False),
    "fade": ("#ffffff", "#d2d2d2", False),
    "sunset": ("#ffdd00", "#ff9e00", True),
}
TILTS = {"up90": 90, "down90": -90, "tilt10": 10, "tilt30": 30, "tilt45": 45}


def rgb(value):
    return np.array([int(value[i : i + 2], 16) for i in (1, 3, 5)], float)


def flat(colour):
    return np.broadcast_to(rgb(colour), (SIZE[1], SIZE[0], 3)).copy()


def texture(seed):
    """Photo-like light and dark: blurred noise at several scales, -1 to 1."""
    random = np.random.default_rng(seed)
    total = np.zeros((SIZE[1], SIZE[0]))
    for cells, weight in ((4, 1.0), (12, 0.5), (40, 0.25), (160, 0.12)):
        small = random.integers(0, 256, (cells * SIZE[1] // SIZE[0] + 1, cells), np.uint8)
        big = Image.fromarray(small).resize(SIZE, Image.Resampling.BICUBIC)
        total += weight * (np.asarray(big, float) / 127.5 - 1)
    return np.clip(total, -1, 1)[..., None]


def backgrounds():
    noise = texture(7)
    half = np.clip((np.arange(SIZE[0]) - SIZE[0] / 2) / 40, 0, 1)[None, :, None]
    dark = np.clip(rgb("#183540") + 24 * noise, 0, 255)
    mid = np.clip(rgb("#274653") + 30 * noise, 0, 255)
    pale = np.clip(rgb("#d9dfe2") + 22 * noise, 0, 255)
    return {
        "dark": flat("#12343f"),
        "white": flat("#ffffff"),
        "photo-dark": dark,
        "photo-mid": mid,
        "photo-pale": pale,
        "photo-half": dark * (1 - half) + pale * half,
    }


def truetype(spec, size):
    """A font from its file, or from a file and the index of a face in it."""
    path, index = (spec, 0) if isinstance(spec, str) else spec
    return ImageFont.truetype(path, size, index=index)


def draw_text(font_name, cap, fill, direction):
    """The text's own colour and coverage, centred on the canvas."""
    path = FONTS[font_name]
    for size in range(10, 400):
        font = truetype(path, size)
        left, top, right, bottom = font.getbbox("S")
        if bottom - top >= cap:
            break
    if direction == "stacked":
        words = "SALE"
        step = round(cap * 1.25)
        mask = Image.new("L", (cap * 3, step * len(words) + cap))
        for i, letter in enumerate(words):
            box = font.getbbox(letter)
            x = (mask.width - (box[2] - box[0])) // 2 - box[0]
            ImageDraw.Draw(mask).text((x, i * step - top + 4), letter, font=font, fill=255)
    else:
        box = font.getbbox(WORDS)
        mask = Image.new("L", (box[2] - box[0] + 8, box[3] - box[1] + 8))
        ImageDraw.Draw(mask).text((4 - box[0], 4 - box[1]), WORDS, font=font, fill=255)
    mask = mask.crop(mask.getbbox())
    if callable(FILLS[fill]):
        colour = Image.fromarray(FILLS[fill](mask.height, mask.width))
        start, end, vertical = "#000000", "#000000", False
    else:
        colour = None
        start, end, vertical = FILLS[fill]
    if direction == "stacked" and vertical:
        # Each stacked letter has its own full gradient.
        t = np.clip((np.arange(mask.height) % step) / cap, 0, 1)[:, None]
    elif vertical:
        t = np.linspace(0, 1, mask.height)[:, None]
    else:
        t = np.linspace(0, 1, mask.width)[None, :]
    t = np.broadcast_to(t, (mask.height, mask.width))[..., None]
    if colour is None:
        colour = Image.fromarray(np.round(rgb(start) * (1 - t) + rgb(end) * t).astype(np.uint8))
    if direction in TILTS:
        # Rotate the colour on an edge-filled canvas so no black bleeds in.
        edge = 200
        grown = np.pad(np.asarray(colour), ((edge, edge), (edge, edge), (0, 0)), "edge")
        angle = TILTS[direction]
        grown = Image.fromarray(grown).rotate(angle, Image.Resampling.BICUBIC, expand=True)
        blank = Image.new("L", (mask.width + 2 * edge, mask.height + 2 * edge))
        blank.paste(mask, (edge, edge))
        mask = blank.rotate(angle, Image.Resampling.BICUBIC, expand=True)
        box = mask.getbbox()
        mask, colour = mask.crop(box), grown.crop(box)
    x, y = (SIZE[0] - mask.width) // 2, (SIZE[1] - mask.height) // 2
    assert x >= PAD and y >= PAD, (font_name, direction, mask.size)
    full = np.zeros((SIZE[1], SIZE[0]))
    full[y : y + mask.height, x : x + mask.width] = np.asarray(mask, float) / 255
    colours = np.zeros((SIZE[1], SIZE[0], 3))
    colours[y : y + mask.height, x : x + mask.width] = np.asarray(colour, float)
    return full, colours, (x, y, mask.width, mask.height)


def luminance(colour):
    c = colour / 255
    c = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    return c @ np.array([0.2126, 0.7152, 0.0722])


def spread(known, values):
    """Give each unknown pixel the value of a known pixel one step closer."""
    height, width = known.shape
    stride = width + 2
    distance = np.full((height + 2, stride), 0)  # the rim is never unknown
    distance[1:-1, 1:-1] = np.where(known, 1, -1)
    padded = np.zeros((height + 2, stride, 3))
    padded[1:-1, 1:-1] = values
    flat_distance, flat_values = distance.reshape(-1), padded.reshape(-1, 3)
    offsets = (-stride, stride, -1, 1, -stride - 1, 1 - stride, stride - 1, stride + 1)
    front = np.flatnonzero(flat_distance == 1)
    step = 1
    while front.size:
        step += 1
        reached = []
        for offset in offsets:
            targets = front + offset
            take = flat_distance[targets] == -1
            targets = targets[take]
            flat_values[targets] = flat_values[front[take]]
            flat_distance[targets] = step
            reached.append(targets)
        front = np.concatenate(reached)
    return distance[1:-1, 1:-1] - 1, padded[1:-1, 1:-1]


def truth(mask, colours, background, area, cap):
    """The correct measurement, from the true text pixels and colours."""
    x, y, w, h = area
    window = np.s_[y : y + h, x : x + w]
    solid = mask[window] > 0.5
    distance, fill = spread(solid, colours[window])
    a, b = luminance(fill), luminance(np.round(background[window]))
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


def plan():
    for font in FONTS:
        for size in CAPS:
            for fill in FILLS:
                yield "style", font, size, fill, "dark", None, "level"
                yield "style", font, size, fill, "photo-dark", None, "level"
            yield "low", font, size, "sunset", "white", None, "level"
            yield "low", font, size, "sunset", "photo-pale", None, "level"
            yield "low", font, size, "white", "photo-half", None, "level"
        for fill in ("white", "sunset"):
            yield "trap", font, "large", fill, "photo-dark", "disc", "level"
            yield "trap", font, "large", fill, "photo-dark", "stripe", "level"
    for font in ("bold", "serif"):
        for direction in (*TILTS, "stacked"):
            yield "turned", font, "large", "white", "photo-dark", None, direction
            yield "turned", font, "large", "sunset", "photo-dark", None, direction
            if direction in ("tilt30", "tilt45"):
                yield "corner", font, "large", "sunset", "photo-mid", None, direction
            yield "turned-low", font, "large", "sunset", "white", None, direction


def main():
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    places = backgrounds()
    entries = []
    for group, font, size, fill, place, trap, direction in plan():
        cap = CAPS[size]
        if direction == "stacked":
            cap = 80
        elif direction != "level":
            cap = 52  # so the turned line fits the picture
        mask, colours, (x, y, w, h) = draw_text(font, cap, fill, direction)
        background = places[place].copy()
        if trap:
            # Close to the text's own colour, so the text is hard to read there.
            near = {"white": "#ebebeb", "sunset": "#ffc83c"}[fill]
            shape = Image.new("L", SIZE)
            draw = ImageDraw.Draw(shape)
            middle = y + h // 2
            if trap == "disc":
                draw.ellipse((x + w // 2 - 90, middle - 90, x + w // 2 + 90, middle + 90), fill=255)
            else:
                draw.rectangle((x + w // 8, middle - 10, x + w - w // 8, middle + 10), fill=255)
            background[np.asarray(shape) > 0] = rgb(near)
        area = (x - PAD, y - PAD, w + 2 * PAD, h + 2 * PAD)
        alpha = mask[..., None]
        image = Image.fromarray(
            np.round(background * (1 - alpha) + colours * alpha).astype(np.uint8)
        )
        name = "-".join(filter(None, (group, font, size, fill, place, trap, direction)))
        image.save(out / f"{name}.png")
        image.save(out / f"{name}.jpg", quality=85)
        Image.fromarray(((mask > 0.5) * 255).astype(np.uint8)).save(out / f"{name}.mask.png")
        entries.append(
            {
                "name": name,
                "group": group,
                "font": font,
                "size": size,
                "fill": fill,
                "background": place,
                "trap": trap,
                "direction": direction,
                "area": area,
                # One colour for methods that need it: the middle of the fill.
                "colour": "".join(
                    f"{int(v):02x}" for v in np.median(colours[mask > 0.5], axis=0)
                ),
                "truth": truth(mask, colours, background, area, cap),
            }
        )
    (out / "cases.json").write_text(json.dumps(entries, indent=1))
    print(len(entries), "cases")


if __name__ == "__main__":
    main()
