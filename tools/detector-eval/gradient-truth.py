"""Work out the truth of the gradient pictures for docs/GRADIENT-BASELINE.md, without the app.

Usage: python3 gradient-truth.py <folder> [held-out] [copies]
Run from the repository root. Needs Pillow and NumPy. Writes
target/detector-eval/gradient-baseline/truth.json, which `cargo eval-detect
--gradient-baseline <folder>` reads, and prints the tables. With `held-out` it does
gradP1, gradP2 and gradP3 instead and writes truth-held-out.json, which
`--gradient-typed <folder> --held-out` reads. gradP3 has only a `v` picture, so the
pictures are also compared with gradP1 v, which has the same photo.

With `copies` as the last argument it also works out the truth of each picture saved
again at quality 90 and 75, exactly as resave.py does: the letters and their true
colours are those of the picture as it is, the background pixels are the copy's own.
It then writes truth-copies.json or truth-held-out-copies.json instead, and the truth
files of the pictures as they are are left as they were.

A text pixel differs from the clean photo by more than LETTER levels in a channel. The
word is in the same place in the three pictures of a photo, so a pixel that differs in
any of them is text in all: near-white letters on haze hardly show in one picture alone.
Where the clean photo does not line up, the pictures are compared with each other, and
the background is read from the text picture, which the text has not changed there.

The true colour of a text pixel is the one drawn at its row or column, read from solid
letter pixels, because the stated gradients are not all drawn as stated.
"""

import io
import json
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

OUT = Path("target/detector-eval/gradient-baseline")
LETTER = 10
EDGE = 2
HAND = 0.12
# Outside the word, a clean photo that lines up differs by noise only (mean levels).
NOISE = 1.0
# The copies of resave.py and `thin_truth::COPIES`.
COPIES = (90, 75)
FILLS = {"v": ("top_to_bottom", "#ffffff", "#ffcc00"),
         "h": ("left_to_right", "#ff3b30", "#ffcc00"),
         "s": ("top_to_bottom", "#ffffff", "#cfd8dc")}


def read(path):
    return np.asarray(Image.open(path).convert("RGB")).astype(int)


def saved_again(path, quality):
    """The picture saved again as JPEG in memory, as resave.py does, and read back."""
    copy = io.BytesIO()
    Image.open(path).convert("RGB").save(copy, "JPEG", quality=quality, subsampling="4:2:0")
    copy.seek(0)
    return np.asarray(Image.open(copy).convert("RGB")).astype(int)


def rgb(text):
    return np.array([int(text[i : i + 2], 16) for i in (1, 3, 5)], float)


def hexed(colour):
    return "#" + "".join(f"{int(round(c)):02x}" for c in colour)


def luminance(colour):
    c = np.asarray(colour, float) / 255
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4) @ (0.2126, 0.7152, 0.0722)


def ratio(a, b):
    a, b = luminance(a), luminance(b)
    return (np.maximum(a, b) + 0.05) / (np.minimum(a, b) + 0.05)


def near(mask, by):
    grown = np.zeros_like(mask)
    for dy in range(-by, by + 1):
        for dx in range(-by, by + 1):
            grown |= np.roll(mask, (dy, dx), (0, 1))
    return grown


def bounds(mask):
    y, x = np.nonzero(mask)
    return [int(x.min()), int(y.min()), int(np.ptp(x)) + 1, int(np.ptp(y)) + 1]


def fill(shape, span, kind, turned):
    """The stated gradient at the middle of every pixel, linear from end to end."""
    change, start, end = FILLS[kind]
    start, end = (end, start) if turned else (start, end)
    x, y, w, h = span
    rows, columns = np.mgrid[: shape[0], : shape[1]] + 0.5
    along = (rows - y) / h if change == "top_to_bottom" else (columns - x) / w
    along = np.clip(along, 0, 1)[..., None]
    return np.rint(rgb(start) + along * (rgb(end) - rgb(start)))


def drawn(picture, solid, kind):
    """The colour the letters really have on each row or column: the median of their solid
    pixels, and between rows without any, a straight line. Also how many solid pixels are more
    than LETTER levels from it, and the colours of the first and last eighth of the letters."""
    down = FILLS[kind][0] == "top_to_bottom"
    if not down:
        picture, solid = picture.transpose(1, 0, 2), solid.T
    lines = np.nonzero(solid.any(1))[0]
    found = [picture[i][solid[i]] for i in lines]
    middle = np.array([np.median(pixels, 0) for pixels in found])
    stray = sum(int((abs(pixels - m).max(1) > LETTER).sum()) for pixels, m in zip(found, middle))
    eighth = (lines[-1] + 1 - lines[0]) / 8
    ends = [np.median(np.concatenate([p for i, p in zip(lines, found) if part(i)]), 0)
            for part in (lambda i: i < lines[0] + eighth, lambda i: i >= lines[-1] + 1 - eighth)]
    every = np.arange(solid.shape[0])
    line = np.rint(np.stack([np.interp(every, lines, middle[:, i]) for i in range(3)], 1))
    colours = np.broadcast_to(line[:, None], picture.shape)
    return (colours if down else colours.transpose(1, 0, 2)), stray, [hexed(c) for c in ends]


def nearest(mask):
    """Row and column of the nearest text pixel of every pixel, by straight distance."""
    best = np.full(mask.shape, np.inf)
    where = np.zeros((2, *mask.shape), int)
    rows, columns = np.indices(mask.shape)
    # The nearest text pixel of each row, then the best of all rows.
    left = np.maximum.accumulate(np.where(mask, columns, -(10**6)), 1)
    right = np.minimum.accumulate(np.where(mask, columns, 10**6)[:, ::-1], 1)[:, ::-1]
    level = np.where(columns - left <= right - columns, left, right)
    for row in np.nonzero(mask.any(1))[0]:
        far = (level[row] - columns) ** 2 + (row - rows) ** 2
        closer = far < best
        best[closer] = far[closer]
        where[0][closer] = row
        where[1][closer] = np.broadcast_to(level[row], mask.shape)[closer]
    return where


def numbers(ratios):
    result = {"background": int(ratios.size), "typical": float(np.sort(ratios)[(ratios.size - 1) // 2]),
              "worst": float(ratios.min())}
    for limit in (4.5, 3.0):
        share = 100 * float((ratios < limit).mean())
        result[str(limit)] = {"failing_pct": share, "verdict": "fail" if share > 5 else "pass"}
    return result


def measure(picture, mask, where, colours, area):
    """All arrays are cut to the same part of the picture, and so is `area`."""
    x, y, w, h = area
    inside = np.s_[y : y + h, x : x + w]
    ratios = ratio(colours[where[0], where[1]][inside], picture[inside])
    return numbers(ratios[~near(mask, EDGE)[inside]])


def boxes_of(folder, file, span):
    """The model box on the word and the hand box. With no model box, the hand box only."""
    x, y, w, h = span
    found = json.loads((folder / f"{file}.areas.json").read_text())["areas"]
    found = [[b["x"], b["y"], b["width"], b["height"]] for b in found]
    model = [b for b in found if b[0] < x + w and x < b[0] + b[2] and b[1] < y + h and y < b[1] + b[3]]
    assert len(model) <= 1, f"{file}: {len(model)} boxes on the word"
    by = round(HAND * h)
    return ({"model": model[0]} if model else {}) | {"hand": [x - by, y - by, w + 2 * by, h + 2 * by]}


def say(t):
    return (f"typical {t['typical']:.2f} worst {t['worst']:.2f} 4.5: {t['4.5']['failing_pct']:.2f}%"
            f" 3: {t['3.0']['failing_pct']:.2f}%")


def differ(pictures):
    """Where any two of the pictures differ by more than LETTER levels in a channel."""
    found = np.zeros(pictures[0].shape[:2], bool)
    for i, a in enumerate(pictures):
        for b in pictures[i + 1 :]:
            found |= abs(a - b).max(-1) > LETTER
    return found


def photo_truth(folder, photo, kinds=tuple(FILLS), partner=None, copies=False):
    """What is found for one photo: its entries and the lines to print. `partner` is a
    picture of the same photo with its word somewhere else, for a photo with one picture."""
    clean = read(folder / f"{photo}.jpg")
    pictures = {kind: read(folder / f"{photo}-{kind}.jpg") for kind in kinds}
    others = [read(folder / partner)] if partner else []
    pairs = differ(list(pictures.values()) + others)
    away = ~near(pairs, 8)
    off = {k: round(float(abs(p - clean)[away].mean()), 4) for k, p in pictures.items()}
    lines_up = max(off.values()) <= NOISE
    each = [abs(p - clean).max(-1) > LETTER for p in pictures.values()]
    if lines_up:
        letters = np.logical_or.reduce(each)
    elif partner:
        # The partner's word is where it differs from its own clean photo, which is this one.
        theirs = abs(others[0] - clean).max(-1) > LETTER
        letters = pairs & ~near(theirs, 3)
        assert not (near(letters, 3) & theirs).any(), f"{photo}: the two words overlap"
    else:
        letters = pairs
    span = bounds(letters)
    solid = ~near(~letters, 3)
    lines = [f"{photo}: off by {off}, lines up {lines_up}; text {span}, {letters.sum()} pixels; by pairs"
             f" {bounds(pairs)}, {(pairs != letters).sum()} pixels differ"]
    boxes = {kind: boxes_of(folder, f"{photo}-{kind}.jpg", span) for kind in kinds}
    corners = [span] + [area for areas in boxes.values() for area in areas.values()]
    x0, y0 = (max(0, min(area[i] for area in corners) - 4) for i in (0, 1))
    x1, y1 = (max(area[i] + area[i + 2] for area in corners) + 4 for i in (0, 1))
    part = np.s_[y0:y1, x0:x1]
    mask, where = letters[part], nearest(letters[part])
    entries = []
    for kind, picture in pictures.items():
        stated = [fill(letters.shape, span, kind, turned) for turned in (False, True)]
        errors = [abs(picture - colours)[solid] for colours in stated]
        turned = int(errors[1].mean() < errors[0].mean())
        real, stray, ends = drawn(picture, solid, kind)
        change, start, end = FILLS[kind]
        start, end = (end, start) if turned else (start, end)
        saved = {q: saved_again(folder / f"{photo}-{kind}.jpg", q) for q in COPIES} if copies else {}
        entry = {"image": f"{photo}-{kind}", "file": f"{photo}-{kind}.jpg", "text_box": span,
                 "lines_up": lines_up, "turned": bool(turned), "change": change, "from": start, "to": end,
                 "ends": ends, "boxes": []}
        lines.append(f" {kind}: turned {bool(turned)}; letters off the stated line by {errors[turned].mean():.2f},"
                     f" at most {errors[turned].max():.0f}; {stray} of {solid.sum()} pixels off their own"
                     f" row or column by over {LETTER}; outer eighths {ends}")
        for name, area in boxes[kind].items():
            local = [area[0] - x0, area[1] - y0, *area[2:]]
            under = clean if lines_up else picture
            other = picture if lines_up else clean
            truth = measure(under[part], mask, where, real[part], local)
            checks = {"other_photo": measure(other[part], mask, where, real[part], local),
                      "straight_line": measure(under[part], mask, where, stated[turned][part], local),
                      "as_truth_md": measure(under[part], mask, where, stated[0][part], local)}
            found = {"name": name, "area": area, "truth": truth, "checks": checks}
            lines.append(f"  {name} {area} n {truth['background']}: {say(truth)}")
            lines += [f"    {check}: {say(t)}" for check, t in checks.items()]
            if copies:
                # The letters of the picture as it is, the background of the copy.
                found["copies"] = {str(q): measure(saved[q][part], mask, where, real[part], local) for q in COPIES}
                lines += [f"    saved at {q}: {say(t)}" for q, t in found["copies"].items()]
            entry["boxes"].append(found)
        entries.append(entry)
    return entries, lines


def main():
    folder = Path(sys.argv[1])
    copies = sys.argv[-1] == "copies"
    if copies:
        sys.argv.pop()
    if sys.argv[2:] == ["held-out"]:
        photos = [("gradP1", ("v", "s"), None), ("gradP2", ("v", "s"), None), ("gradP3", ("v",), "gradP1-v.jpg")]
        name = "truth-held-out.json"
    else:
        photos = [("gradN", tuple(FILLS), None), ("grad2", tuple(FILLS), None)]
        name = "truth.json"
    with ProcessPoolExecutor(2) as pool:
        found = list(pool.map(photo_truth, *zip(*[(folder, *photo, copies) for photo in photos])))
    if copies:
        name = name.replace(".json", "-copies.json")
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / name).write_text(json.dumps([e for entries, _ in found for e in entries], indent=1))
    print("\n".join(line for _, lines in found for line in lines))


if __name__ == "__main__":
    main()
