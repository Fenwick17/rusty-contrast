"""Work out where failing pixels lie and how wide text edges are.

Usage: python3 edge-band.py
Run from the repository root after `cargo eval-detect --edge-band <folder>`.
Needs NumPy. If `cargo eval-detect --edge-band-sets` was run, the drawn sets are
added up too. Prints the tables of docs/EDGE-BAND-DIAGNOSIS.md. The definitions are in
that document.
"""

import json
from collections import defaultdict
from pathlib import Path

import numpy as np

OUT = Path("target/detector-eval")
TEXT, BACKGROUND = 1, 3
GROUPS = ((3, 3), (4, 4), (5, 8), (9, 16), (17, 10**6))


def load(line):
    x, y, w, h = line["crop"]
    data = np.fromfile(OUT / "edge-band" / f"{line['image']}-{line['line']}.bin", np.uint8)
    data = data.reshape(h, w, 5)
    ax, ay, aw, ah = line["area"]
    inside = np.s_[ay - y : ay - y + ah, ax - x : ax - x + aw]
    return data[..., :3].astype(float), data[..., 3], data[..., 4], inside


def rgb(text):
    return np.array([int(text[i : i + 2], 16) for i in (1, 3, 5)], float)


def distances(text):
    """Chebyshev distance to the nearest text pixel."""
    far = np.where(text, 0, 10**6)
    reached, step = text.copy(), 0
    while not reached.all() and step < max(text.shape):
        step += 1
        padded = np.pad(reached, 1)
        grown = np.zeros_like(reached)
        for dy in range(3):
            for dx in range(3):
                grown |= padded[dy : dy + reached.shape[0], dx : dx + reached.shape[1]]
        far[grown & ~reached] = step
        reached = grown
    return far


def on_blend_line(pixels, fill, background):
    """The ratio audit's blend test, without its limit of 3 or 4 px."""
    along = background - fill
    t = np.clip(((pixels - fill) @ along) / max(along @ along, 1e-9), 0, 1)
    off = np.linalg.norm(pixels - (fill + t[..., None] * along), axis=-1)
    return (off <= 12) & (t <= 0.9)


def in_gap(text, reach=8):
    """Text within `reach` px on both sides, along the row or along the column."""

    def seen(shift, axis):
        result = np.zeros_like(text)
        for step in range(1, reach + 1):
            moved = np.roll(text, shift * step, axis)
            edge = [slice(None)] * 2
            edge[axis] = slice(0, step) if shift > 0 else slice(-step, None)
            moved[tuple(edge)] = False
            result |= moved
        return result

    return (seen(1, 0) & seen(-1, 0)) | (seen(1, 1) & seen(-1, 1))


def shapes(text):
    """Joined text pixels (8 neighbours): top, bottom, left, right, pixels."""
    label = np.zeros(text.shape, int)
    found = []
    for y, x in zip(*np.nonzero(text)):
        if label[y, x]:
            continue
        label[y, x] = len(found) + 1
        todo, box, count = [(y, x)], [y, y, x, x], 0
        while todo:
            cy, cx = todo.pop()
            count += 1
            box = [min(box[0], cy), max(box[1], cy), min(box[2], cx), max(box[3], cx)]
            for ny in range(max(cy - 1, 0), min(cy + 2, text.shape[0])):
                for nx in range(max(cx - 1, 0), min(cx + 2, text.shape[1])):
                    if text[ny, nx] and not label[ny, nx]:
                        label[ny, nx] = len(found) + 1
                        todo.append((ny, nx))
        found.append((*map(int, box), count))
    return found


def edge_widths(pixels, text, fill):
    """(10% to 90% width, distance of the 90% point from the last text pixel) along
    rows and columns, at edges that are square to them."""
    widths = []
    for image, mask in ((pixels, text), (pixels.transpose(1, 0, 2), text.T)):
        for flip in (False, True):
            p = image[:, ::-1] if flip else image
            m = mask[:, ::-1] if flip else mask
            places = {}
            # A text pixel followed by no text for 12 px.
            for y, x in zip(*np.nonzero(m[:, :-13])):
                if m[y, x + 1 : x + 13].any():
                    continue
                beyond = p[y, x + 8 : x + 13]
                if np.ptp(beyond, axis=0).max() > 12:
                    continue
                along = beyond.mean(axis=0) - fill
                if np.linalg.norm(along) < 80:
                    continue
                t = ((p[y, x : x + 13] - fill) @ along) / (along @ along)

                def cross(level):
                    at = int(np.argmax(t >= level))
                    if at == 0:
                        return None
                    return at - 1 + (level - t[at - 1]) / (t[at] - t[at - 1])

                low, middle, high = cross(0.1), cross(0.5), cross(0.9)
                if middle is not None and high is not None:
                    # Inside the first pixel the 10% point is at most half a pixel in.
                    places[y, x] = ((high - (low or 0.0), high), x + middle)
            by_row = defaultdict(list)
            for (y, _), (width, middle) in places.items():
                by_row[y].append((width, middle))
            for y, items in by_row.items():
                for width, middle in items:
                    square = all(
                        any(abs(other - middle) <= 0.35 for _, other in by_row.get(y + d, []))
                        for d in (-2, 2)
                    )
                    if square:
                        widths.append(width)
    return widths


def stroke_depth(text):
    """Median over the shapes of at least 20 px of their greatest depth: the
    Chebyshev distance to the nearest pixel that is not text."""
    depth = distances(~text)
    found = [depth[t : b + 1, l : r + 1].max() for t, b, l, r, n in shapes(text) if n >= 20]
    return float(np.median(found)) if found else 0.0


def ratios(pixels, fill):
    def light(c):
        c = np.asarray(c) / 255
        return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4) @ (
            0.2126,
            0.7152,
            0.0722,
        )

    a, b = light(pixels), light(fill)
    return (np.maximum(a, b) + 0.05) / (np.minimum(a, b) + 0.05)


def one_line(line):
    """Where the failing pixels of one line lie."""
    pixels, kinds, bands, inside = load(line)
    fill = rgb(line["truth"])
    pixels, kinds, bands = pixels[inside], kinds[inside], bands[inside]
    text, measured = kinds == TEXT, kinds == BACKGROUND
    failing = measured & (bands != 1)
    median = np.sort(pixels[measured], axis=0)[measured.sum() // 2]
    blend, gap, far = on_blend_line(pixels, fill, median), in_gap(text), distances(text)
    ratio = ratios(pixels, fill)
    found = [shape for shape in shapes(text) if shape[4] >= 20]
    bottom = max(shape[1] for shape in found)
    # Letters stand on the line; the shortest of them gives the x-height.
    top = max(shape[0] for shape in found if shape[1] >= bottom - 30)
    print(f"line {line['line']}: {failing.sum()} of {measured.sum()} fail, median background"
          f" {median.astype(int).tolist()}, above x-height (row {top}): {failing[:top].sum()}")
    for low, high in GROUPS:
        ring = (far >= low) & (far <= high)
        here, alike = failing & ring, measured & ring
        middle = np.median(ratio[here]).round(2) if here.any() else "-"
        print(f"  {low} to {min(high, 999)} px: {here.sum()} of {alike.sum()}; on blend line"
              f" {(here & blend).sum()} (of all {(alike & blend).sum()}), gap {(here & gap).sum()},"
              f" above x-height {here[:top].sum()}, median failing ratio {middle}")
    groups = sorted(shapes(failing), key=lambda shape: -shape[4])
    print("  largest joined failing groups:", [shape[4] for shape in groups[:5]])
    above = {f"columns {l} to {r}": [int(failing[:t, l : r + 1].sum()), int(measured[:t, l : r + 1].sum())]
             for t, b, l, r, _ in found if t >= top - 1 and t > 20}
    print("  failing and measured above each short letter:", above)
    for t, b, l, r, _ in found:
        for t2, b2, l2, r2, _ in found:
            if b < t2 and l >= l2 - 4 and r <= r2 + 4:  # a dot above its stem
                box = np.s_[b + 1 : t2, l : r + 1]
                print(f"  dot and stem: {failing[box].sum()} of {measured[box].sum()} fail, by px from text",
                      {d: int((failing[box] & (far[box] == d)).sum()) for d in range(3, 8)},
                      "median ratio by row",
                      [float(np.median(ratio[y, l + 3 : r - 2]).round(1)) for y in range(b + 1, t2)])


def sets():
    path = OUT / "edge-band-sets.json"
    if not path.exists():
        return
    cases = json.loads(path.read_text())
    print("drawn sets, NOT INDEPENDENT (truth leaves out 2 px)")
    for name in ("gradient-dev", "sky-dev", "patch-dev"):
        chosen = [case for case in cases if case["case"]["set"] == name]
        for at, band in enumerate((2, 3, 4)):
            count = defaultdict(int)
            for case in chosen:
                fails = case["case"]["truth"]["failing_pct"] > 5
                count[("true FAIL " if fails else "true PASS ") + case["bands"][at]["status"]] += 1
            lost = [case["background_left_out"][at] / case["true_background"]
                    for case in chosen if case["true_background"]]
            print(name, band, dict(sorted(count.items())),
                  f"median true background left out {100 * np.median(lost):.1f}%" if lost else "")
    for case in cases:
        kinds = [band["status"] for band in case["bands"]]
        if len(set(kinds)) > 1:
            print(case["case"]["name"], case["extension"], case["case"]["area"], kinds,
                  f"true {case['case']['truth']['failing_pct']:.2f}",
                  [round(band["failing_pct"], 2) for band in case["bands"]])


def main():
    lines = json.loads((OUT / "edge-band.json").read_text())
    lines.sort(key=lambda line: (line["image"], line["line"]))
    widths, sizes = defaultdict(list), {}
    print("stroke depth, then failing % with bands of 2 to 6 px")
    for line in lines:
        pixels, kinds, _, inside = load(line)
        fill = rgb(line["truth"])
        widths[line["image"]] += edge_widths(pixels, (np.abs(pixels - fill) <= 12).all(-1), fill)
        sizes[line["image"]] = line["image_size"]
        bands = [f"{band['status'][:4]} {band['failing_pct']:.2f}" for band in line["bands"]]
        print(line["image"], line["line"], stroke_depth(kinds[inside] == TEXT), bands)
    for line in lines:
        if line["image"] == "photo-text-black.jpg":
            one_line(line)
    print("image, size, edges, 10-90% width: median, quarters; reach of 90% point: median, 95th")
    for image, found in widths.items():
        wide, reach = np.array(found).T
        print(image, sizes[image], len(found), np.percentile(wide, (50, 25, 75)).round(2).tolist(),
              np.percentile(reach, (50, 95)).round(2).tolist())
    sets()


main()
