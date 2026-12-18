"""Changed copies of T1 and T3 for docs/THIN-TEXT-DIAGNOSIS.md: one thing at a time.

Usage: python3 thin-text-variants.py
Run from the repository root after node/thin_text.mjs has stored the decoded
pictures. Needs NumPy and Pillow. Writes PNGs and job-variants.json to
target/detector-eval/thin-text/. The copies stay on this computer.

smooth  the letters as they are, on the same picture heavily blurred (81 px box)
swap    T1 only: line 1 drawn where line 2 was and the other way round
thick1, thick2, thick3  the letters grown by 1, 2 or 3 px on every side
"""

import json
from pathlib import Path

import numpy as np
from PIL import Image

OUT = Path("target/detector-eval/thin-text")
BOXES = {
    "T1": [(275, 267, 538, 198), (296, 564, 476, 208), (313, 869, 459, 186)],
    "T3": [(252, 683, 581, 188), (362, 915, 373, 202), (215, 1167, 646, 191)],
}
FILL = {"T1": 255.0, "T3": 0.0}


def grow(mask, by):
    padded = np.pad(mask, by)
    result = np.zeros_like(mask)
    for dy in range(2 * by + 1):
        for dx in range(2 * by + 1):
            result |= padded[dy : dy + mask.shape[0], dx : dx + mask.shape[1]]
    return result


def blur(pixels, keep, radius):
    """Mean of the `keep` pixels in a square."""
    def total(values):
        padded = np.pad(values, ((radius + 1, radius), (radius + 1, radius), (0, 0))).cumsum(0).cumsum(1)
        k = 2 * radius + 1
        return padded[k:, k:] - padded[:-k, k:] - padded[k:, :-k] + padded[:-k, :-k]

    weight = keep[..., None].astype(float)
    return total(pixels * weight) / np.maximum(total(weight), 1e-9)


def main():
    images = []
    for name, boxes in BOXES.items():
        picture = np.fromfile(OUT / "shipped" / f"{name}.rgba", np.uint8).reshape(1920, 1080, 4)[..., :3].astype(float)
        fill = FILL[name]
        text = np.zeros(picture.shape[:2], bool)
        for x, y, w, h in boxes:
            part = np.s_[y - 5 : y + h + 5, x - 5 : x + w + 5]
            text[part] = (np.abs(picture[part] - fill) <= 24).all(-1)
        around = grow(text, 3)
        empty = np.where(around[..., None], blur(picture, ~around, 8), picture)
        ray = fill - empty
        ink = np.clip(((picture - empty) * ray).sum(-1) / np.maximum((ray**2).sum(-1), 1e-9), 0, 1)
        ink = np.where(text, 1.0, np.where(around, ink, 0.0))

        def draw(ground, ink):
            return ground + (fill - ground) * ink[..., None]

        variants = {"as-is": picture, "smooth": draw(blur(empty, np.ones_like(text), 40), ink)}
        for by in (1, 2, 3):
            variants[f"thick{by}"] = draw(empty, np.maximum(ink, grow(text, by)))
        if name == "T1":
            swapped = ink.copy()
            (xa, ya, wa, ha), (xb, yb, wb, hb) = boxes[:2]
            a, b = ink[ya : ya + ha, xa : xa + wa].copy(), ink[yb : yb + hb, xb : xb + wb].copy()
            swapped[ya - 5 : ya + ha + 5, xa - 5 : xa + wa + 5] = 0
            swapped[yb - 5 : yb + hb + 5, xb - 5 : xb + wb + 5] = 0
            swapped[ya : ya + hb, xb : xb + wb] = b
            swapped[yb : yb + ha, xa : xa + wa] = a
            variants["swap"] = draw(empty, swapped)
        for kind, pixels in variants.items():
            path = OUT / f"variant-{name}-{kind}.png"
            Image.fromarray(np.clip(pixels.round(), 0, 255).astype(np.uint8)).save(path)
            images.append({"name": f"{name}-{kind}", "path": str(path), "areas": boxes,
                           "truth": "#ffffff" if fill else "#000000"})
    job = {"images": images, "runs": [{"name": "960", "long": 960}], "repeats": 1, "dump": False}
    (OUT / "job-variants.json").write_text(json.dumps(job))


main()
