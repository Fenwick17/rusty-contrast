"""Stroke widths and detector maps for docs/THIN-TEXT-DIAGNOSIS.md.

Usage: python3 thin-text.py --jobs <folder> | --corpus | (nothing)
Run from the repository root. --jobs writes the job files for node/thin_text.mjs
(the document has the order of the commands); --corpus adds up the corpus runs.
Needs NumPy. The definitions are in the document.
"""

import json
import sys
from pathlib import Path

import numpy as np

OUT = Path("target/detector-eval/thin-text")
# Text colour, and a region round each line that holds no other line.
LINES = {
    "T1": ((255, 255, 255), [("line 1", (255, 240, 580, 245)), ("line 2", (286, 554, 496, 228)), ("line 3", (303, 859, 479, 206))]),
    "T2": ((0, 0, 0), [("line 1", (290, 90, 550, 215)), ("line 2", (285, 325, 480, 220)), ("line 3", (285, 570, 445, 210))]),
    "T3": ((0, 0, 0), [("line 1", (252, 683, 581, 188)), ("line 2", (362, 915, 373, 202)), ("line 3", (215, 1167, 646, 191))]),
}
PIXEL, BOX = 0.3, 0.6
SIDE = 7  # px on each side of a stroke in which its ink is added up


def picture(path, width, height):
    return np.fromfile(path, np.uint8).reshape(height, width, 4)[..., :3].astype(float)


def light(c):
    c = np.asarray(c, float) / 255
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4) @ (0.2126, 0.7152, 0.0722)


def contrast(a, b):
    a, b = light(a), light(b)
    return (np.maximum(a, b) + 0.05) / (np.minimum(a, b) + 0.05)


def strokes(pixels, fill, side=SIDE):
    """(width, strongest ink) of every straight stroke crossed by a row of `pixels`.

    Ink is how far a pixel is from the background to the text colour. The background is
    read 2 px wide beyond `side` on both sides of the stroke and joined by a straight line. The width is the sum
    of the ink, so a blurred stroke keeps its width. The stroke must stay within half a
    pixel of its place 3 rows up and down."""
    height, width, _ = pixels.shape
    offsets = np.arange(-side, side + 1)
    found = {}
    middle = slice(side + 2, width - side - 2)
    left = (pixels[:, : width - 2 * side - 4] + pixels[:, 1 : width - 2 * side - 3]) / 2
    right = (pixels[:, 2 * side + 3 : -1] + pixels[:, 2 * side + 4 :]) / 2
    even = np.abs(left - right).max(-1) <= 40
    along = fill - (left + right) / 2
    length = np.linalg.norm(along, axis=-1)
    good = even & (length >= 60)
    centre = pixels[:, middle]
    ink = (((centre - (left + right) / 2) * along).sum(-1)) / np.maximum(length, 1e-9) ** 2
    for y, x in zip(*np.nonzero(good & (ink >= 0.25))):
        at = x + side + 2
        share = (offsets + side + 1.5) / (2 * side + 3)
        ground = left[y, x] + (right[y, x] - left[y, x]) * share[:, None]
        ray = fill - ground
        t = ((pixels[y, at - side : at + side + 1] - ground) * ray).sum(-1) / (ray**2).sum(-1)
        if t[side] < t.max() - 1e-9 or np.abs(t[[0, 1, -2, -1]]).max() > 0.12:
            continue  # not the strongest point, or something else is close
        total = t.sum()
        found[y, at] = (total, t.max(), at + (t * offsets).sum() / total)
    rows = {}
    for (y, _), value in found.items():
        rows.setdefault(y, []).append(value)
    return [
        value[:2]
        for y, values in rows.items()
        for value in values
        if all(any(abs(other[2] - value[2]) <= 0.5 for other in rows.get(y + d, [])) for d in (-3, 3))
    ]


def both_ways(pixels, fill, side=SIDE):
    upright = strokes(pixels, fill, side)
    level = strokes(pixels.transpose(1, 0, 2), fill, side)
    return upright, level


def components(mask, values):
    """Joined cells (8 neighbours) of `mask`: box, cells and mean value."""
    seen, found = np.zeros_like(mask), []
    for start in zip(*np.nonzero(mask)):
        if seen[start]:
            continue
        seen[start], todo, cells = True, [start], []
        while todo:
            y, x = todo.pop()
            cells.append((y, x))
            for ny in range(max(y - 1, 0), min(y + 2, mask.shape[0])):
                for nx in range(max(x - 1, 0), min(x + 2, mask.shape[1])):
                    if mask[ny, nx] and not seen[ny, nx]:
                        seen[ny, nx] = True
                        todo.append((ny, nx))
        ys, xs = np.array(cells).T
        found.append((xs.min(), ys.min(), xs.max() + 1, ys.max() + 1, len(cells), values[ys, xs].mean()))
    return found


def tight(pixels, fill, region):
    """The box round the text-coloured pixels of a region."""
    x, y, w, h = region
    ink = (np.abs(pixels[y : y + h, x : x + w] - fill) <= 24).all(-1)
    ys, xs = np.nonzero(ink)
    return int(x + xs.min()), int(y + ys.min()), int(np.ptp(xs) + 1), int(np.ptp(ys) + 1), ink


def covered(truth, boxes):
    """Share of the true box that boxes cover, and the box count touching it."""
    x, y, w, h = truth
    grid = np.zeros((h, w), bool)
    touching = 0
    for b in boxes:
        x0, y0 = max(0, int(b["x"] - x)), max(0, int(b["y"] - y))
        x1, y1 = min(w, int(b["x"] + b["width"] - x)), min(h, int(b["y"] + b["height"] - y))
        if x1 > x0 and y1 > y0:
            grid[y0:y1, x0:x1] = True
            touching += 1
    return grid.mean(), touching


def thin():
    results = json.loads((OUT / "sizes/results.json").read_text())
    for name, (fill, lines) in LINES.items():
        fill = np.array(fill, float)
        full = picture(OUT / "shipped" / f"{name}.rgba", 1080, 1920)
        truths = []
        print(f"\n{name}")
        for label, region in lines:
            x, y, w, h, ink = tight(full, fill, region)
            truths.append((label, (x, y, w, h)))
            part = full[region[1] : region[1] + region[3], region[0] : region[0] + region[2]]
            upright, level = both_ways(part, fill)
            far = np.ones(ink.shape, bool)
            for dy in range(-6, 7):
                for dx in range(-6, 7):
                    far &= ~np.roll(ink, (dy, dx), (0, 1))
            around = part[far]
            ratio = contrast(around, fill)
            median = np.median(around, axis=0).astype(int).tolist()
            print(f" {label}: tight box {x, y, w, h}; stroke px upright"
                  f" {np.median([s[0] for s in upright]):.2f} (n {len(upright)}), level"
                  f" {np.median([s[0] for s in level]):.2f} (n {len(level)}); strongest ink"
                  f" {np.median([s[1] for s in upright]):.2f} / {np.median([s[1] for s in level]):.2f};"
                  f" text-coloured px {100 * ink.mean():.1f}%; background {median}, contrast median"
                  f" {np.median(ratio):.2f}, 5% {np.percentile(ratio, 5):.2f}; background light spread"
                  f" {(255 * np.std(light(around))).round(1)}")
        for r in (r for r in results if r["image"] == name):
            w, h = r["input"]
            prob = np.fromfile(OUT / "sizes" / f"{name}-{r['run']}.f32", np.float32).reshape(h, w)
            seen = picture(OUT / "sizes" / f"{name}-{r['run']}.rgba", w, h)
            sx, sy = w / 1080, h / 1920
            parts = components(prob > PIXEL, prob)
            print(f" run {r['run']} input {w}x{h} tiles {r['tiles']} ms {np.median(r['times']):.0f}"
                  f" memory {r['memory'] / 2**20:.0f} MiB boxes {len(r['boxes'])}")
            used = [False] * len(r["boxes"])
            for label, (x, y, bw, bh) in truths:
                x0, y0, x1, y1 = int(x * sx), int(y * sy), int((x + bw) * sx), int((y + bh) * sy)
                inside = prob[y0:y1, x0:x1]
                touching = sorted(((int(p[4]), round(float(p[5]), 2)) for p in parts
                                   if p[0] < x1 and p[2] > x0 and p[1] < y1 and p[3] > y0), reverse=True)
                upright, level = both_ways(seen[max(y0 - 12, 0) : y1 + 12, max(x0 - 12, 0) : x1 + 12], fill)
                strongest = [s[1] for s in upright + level]
                share, count = covered((x, y, bw, bh), r["boxes"])
                print(f"   {label}: max {inside.max():.2f} mean {inside.mean():.3f} over 0.3:"
                      f" {100 * (inside > PIXEL).mean():.0f}%; parts (cells, mean) {touching[:4]};"
                      f" covered {100 * share:.0f}% by {count}; ink left {np.median(strongest) if strongest else 0:.2f}"
                      f" (n {len(strongest)})")
                for i, b in enumerate(r["boxes"]):
                    ox = min(b["x"] + b["width"], x + bw) - max(b["x"], x)
                    oy = min(b["y"] + b["height"], y + bh) - max(b["y"], y)
                    used[i] |= ox > 0 and oy > 0
            print(f"   boxes on no text: {used.count(False)}")


def colours():
    """Why one solid colour is or is not found: its place among the commonest colours of
    the box (5 bits a channel; the estimator takes 8) and how much of the line it fills."""
    for image in json.loads((OUT / "job-shipped.json").read_text())["images"]:
        fill = np.array(LINES[image["name"]][0])
        full = picture(OUT / "shipped" / f"{image['name']}.rgba", 1080, 1920).astype(int)
        for number, (x, y, w, h) in enumerate(image["areas"][:3], 1):
            part = full[y : y + h, x : x + w]
            values, counts = np.unique((part >> 3) @ (1024, 32, 1), return_counts=True)
            own = counts[values == (fill >> 3) @ (1024, 32, 1)].sum()
            mask = (np.abs(part - fill) <= 12).all(-1)
            shapes = [c for c in components(mask, mask * 1.0) if c[3] - c[1] >= 6 and c[4] >= 8]
            x0, y0 = min(c[0] for c in shapes), min(c[1] for c in shapes)
            x1, y1 = max(c[2] for c in shapes), max(c[3] for c in shapes)
            print(f"{image['name']} line {number}: place {(counts > own).sum() + 1}, share"
                  f" {100 * own / part[..., 0].size:.1f}%, fill"
                  f" {100 * sum(c[4] for c in shapes) / ((x1 - x0) * (y1 - y0)):.1f}%")


def jobs(folder):
    folder = Path(folder).resolve()

    def boxes(name):
        return [[a["x"], a["y"], a["width"], a["height"]] for a in json.loads((folder / name).read_text())["areas"]]

    files = (("T1", "thin-text", "thin-text.jpg.areas.json"), ("T2", "thin-text-2", "thin-text-2.jpg.areas.json"),
             ("T3", "thin-text-3", "thin-text-3.hand-boxes.areas.json"))
    images = [{"name": name, "path": str(folder / f"{file}.jpg"), "areas": boxes(areas),
               "truth": "#%02x%02x%02x" % LINES[name][0]} for name, file, areas in files]
    runs = [{"name": str(n), "long": n} for n in (960, 1280, 1600, 1920, 2560)]
    runs += [{"name": f"tiles{n}", "long": 1920, "tile": n, "overlap": 320} for n in (960, 640)]
    plain = [{"name": i["name"], "path": i["path"]} for i in images]
    others = [{"name": f.stem, "path": str(f)} for f in sorted(Path("tests/corpus/real").glob("*.jpg"))]
    others += [{"name": "H1", "path": str(folder / "DSC09737.jpg")}, {"name": "H2", "path": str(folder / "DSC09480.jpg")}]
    OUT.mkdir(parents=True, exist_ok=True)
    for name, job in {
        "shipped": {"images": images, "runs": runs[:1], "repeats": 1, "dump": True},
        "sizes": {"images": plain, "runs": runs, "repeats": 3, "dump": True},
        "corpus": {"images": others, "runs": runs, "repeats": 1, "dump": False},
    }.items():
        (OUT / f"job-{name}.json").write_text(json.dumps(job))


def corpus():
    """Labelled lines covered, and boxes that are mostly not on a labelled line."""
    results = json.loads((OUT / "corpus/results.json").read_text())
    table = {}
    for r in results:
        if r["image"] in ("H1", "H2"):
            table.setdefault(("H", r["run"]), []).append((r["image"], len(r["boxes"]), r["times"][0], r["memory"]))
            continue
        path = Path("tests/corpus/real") / f"{r['image']}.jpg.areas.json"
        areas = [(a["x"], a["y"], a["width"], a["height"]) for a in json.loads(path.read_text())["areas"]]
        found = sum(covered(a, r["boxes"])[0] >= 0.8 for a in areas)
        extra = 0
        for b in r["boxes"]:
            on = sum(max(0, min(b["x"] + b["width"], x + w) - max(b["x"], x))
                     * max(0, min(b["y"] + b["height"], y + h) - max(b["y"], y)) for x, y, w, h in areas)
            extra += on < 0.3 * b["width"] * b["height"]
        table.setdefault(("corpus", r["run"]), []).append((r["image"], found, extra, r["times"][0], len(areas)))
    for (kind, run), rows in table.items():
        if kind == "H":
            print(kind, run, [(row[0], "boxes", row[1], f"{row[2]:.0f} ms") for row in rows])
        else:
            print(f"corpus {run}: lines covered {sum(r[1] for r in rows)} of {sum(r[4] for r in rows)}, boxes not on"
                  f" a label {sum(r[2] for r in rows)} on {sum(r[2] > 0 for r in rows)} images, median"
                  f" {np.median([r[3] for r in rows]):.0f} ms", [(r[0], r[2]) for r in rows if r[2]][:6])


if __name__ == "__main__":
    if "--jobs" in sys.argv:
        jobs(sys.argv[sys.argv.index("--jobs") + 1])
    elif "--corpus" in sys.argv:
        corpus()
    else:
        colours()
        thin()
