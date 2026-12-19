"""Work out the true background of drawn cases for docs/BACKGROUND-AUDIT.md.

Usage: python3 background-truth.py
Run from the repository root after drawing sky-dev and patch-dev. Needs Pillow
and NumPy. Writes target/detector-eval/background-audit/: truth.json, and for
each case a map of the picture (0 letter, 128 within 2 px of one, 255 background).
Pictures with hidden letters also get a map of the patch over them (255 patch).

The letters are drawn again with the code of the sets. Every fully covered pixel
must have the exact text colour in the stored PNG, or the script stops. A pixel
with no ink is the true background, so it is read from the stored PNG.
"""

import importlib.util
import json
import random
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

HERE = Path(__file__).parent
OUT = Path("target/detector-eval")
CASES = 200


def load(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}-cases.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


sky, patch = load("sky"), load("patch")


def sky_ink(case):
    chosen = sky.SETS["dev"]
    middle = int(case["name"].split("-")[-3])
    path = chosen["fonts"][case["font"]]
    return sky.draw(chosen["words"], path, sky.CAPS[case["size"]], middle)[0]


def patch_ink(case):
    chosen = patch.SETS["dev"]
    cap = int(case["size"])
    font = patch.font_of_cap(chosen["fonts"][case["font"]], cap)
    l, t, r, b = font.getbbox(chosen["words"])
    space = round(1.2 * cap) + 12
    text = Image.new("L", (r - l + 2 * space, b - t + 2 * space))
    ImageDraw.Draw(text).text((space - l, space - t), chosen["words"], font=font, fill=255)
    return np.asarray(text, float) / 255


def patch_cover(case, shape):
    """Where the patch over the hidden letters can be. A cloud is taken at its widest."""
    chosen = patch.SETS["dev"]
    cap, hidden = int(case["size"]), int(case["group"].split()[0])
    words, start = chosen["words"], chosen["start"]
    font = patch.font_of_cap(chosen["fonts"][case["font"]], cap)
    l, t, _, _ = font.getbbox(words)
    space, more = round(1.2 * cap) + 12, max(1, 0.06 * cap)
    left = space - l + font.getlength(words[:start])
    right = space - l + font.getlength(words[: start + hidden])
    letters = Image.new("L", (shape[1], shape[0]))
    ImageDraw.Draw(letters).text(
        (left, space - t), words[start : start + hidden], font=font, fill=255
    )
    _, top, _, bottom = letters.getbbox()
    left, top, right, bottom = left - more, top - more, right + more, bottom + more
    y, x = np.mgrid[: shape[0], : shape[1]]
    if case["fill"] == "round":
        wide, high = 0.71 * (right - left) + 1, 0.71 * (bottom - top) + 1
        middle_x, middle_y = (left + right) / 2, (top + bottom) / 2
        return ((x - middle_x) / wide) ** 2 + ((y - middle_y) / high) ** 2 <= 1
    by = 1 if case["fill"] == "block" else 0.35 * (bottom - top)
    return (x >= left - by) & (x <= right + by) & (y >= top - by) & (y <= bottom + by)


def measure(case, ink, picture):
    fill = sky.rgb(case["colour"])
    assert ink.shape == picture.shape[:2], case["name"]
    assert (picture[ink == 1] == fill).all(), case["name"]
    near = np.zeros(ink.shape, bool)
    for dy in range(-2, 3):
        for dx in range(-2, 3):
            near |= np.roll(ink > 0, (dy, dx), (0, 1))
    x, y, w, h = case["area"]
    inside = np.s_[y : y + h, x : x + w]
    behind = picture[inside][~near[inside]]
    a, b = sky.variety.luminance(fill), sky.variety.luminance(behind.astype(float))
    ratio = (np.maximum(a, b) + 0.05) / (np.minimum(a, b) + 0.05)
    kinds = np.where(ink > 0, 0, np.where(near, 128, 255)).astype(np.uint8)
    return kinds, {
        "failing_pct": 100 * float((ratio < 4.5).mean()),
        "worst": float(ratio.min()),
        "median": float(np.median(ratio)),
    }


def main():
    out = OUT / "background-audit"
    out.mkdir(parents=True, exist_ok=True)
    entries = []
    for name, draw in (("gradient-dev", None), ("sky-dev", sky_ink), ("patch-dev", patch_ink)):
        cases = json.loads((OUT / name / "cases.json").read_text())
        cases = [case for case in cases if "-soft-" not in case["name"]]
        for case in random.Random(18).sample(cases, CASES):
            entry = {key: case[key] for key in ("name", "group", "fill", "colour", "box", "area")}
            entry |= {"set": name, "kinds": None, "cover": None}
            if draw is None:
                entry["truth"] = case["truth"]["box"]
            else:
                stored = Image.open(OUT / name / f"{case['name']}.png").convert("RGB")
                kinds, entry["truth"] = measure(case, draw(case), np.asarray(stored))
                entry["kinds"] = f"{name}-{case['name']}.png"
                Image.fromarray(kinds).save(out / entry["kinds"])
                if name == "patch-dev" and not case["group"].startswith("0"):
                    assert case["truth"]["box"]["status"] == "fail", case["name"]
                    entry["cover"] = f"cover-{case['name']}.png"
                    cover = patch_cover(case, kinds.shape)
                    Image.fromarray(np.where(cover, 255, 0).astype(np.uint8)).save(
                        out / entry["cover"]
                    )
            entries.append(entry)
    (out / "truth.json").write_text(json.dumps(entries, indent=1))
    print(len(entries), "cases; every redrawn mask fits its picture")


main()
