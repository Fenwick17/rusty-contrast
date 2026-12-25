"""What today's code gives on the slanted set: step 2 of "Turned boxes from Find text".

Usage: python3 slant-look.py --jobs <picture folder> <truth file> <run folder> <parts>
       python3 slant-look.py <picture folder> <truth file> <run folder>
Run from the repository root. --jobs writes the job files for node/thin_text.mjs, which
runs the app's own code in Chromium; then the second form reads its boxes and maps. The
terms (found, missed, shape, coverage) are those fixed in docs/DETECTOR-EVAL.md. Needs
Pillow and NumPy.
"""

import csv
import hashlib
import json
import sys
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

SHAPE, SCORE, UNCLIP = 0.3, 0.6, 1.2


def load(truth):
    groups = defaultdict(list)
    for line in csv.DictReader(open(truth)):
        groups[line["name"]].append(line)
    return groups


def write_jobs(folder, truth, run, parts):
    run.mkdir(parents=True, exist_ok=True)
    names = list(load(truth))
    for part in range(parts):
        images = [
            {"name": name, "path": str((folder / f"{name}.jpg").resolve())}
            for name in names[part::parts]
        ]
        job = {"images": images, "runs": [{"name": "today", "long": 960}], "dump": "maps"}
        (run / f"job-{part}.json").write_text(json.dumps(job))


def page_box(box, size):
    """The page's rounding (clampArea in web/state.js)."""
    w, h = (min(max(1, int(np.floor(box[k] + 0.5))), s) for k, s in zip(("width", "height"), size))
    x = min(max(0, int(np.floor(box["x"] + 0.5))), size[0] - w)
    y = min(max(0, int(np.floor(box["y"] + 0.5))), size[1] - h)
    return x, y, w, h


def join(marked):
    """Number the shapes of marked pixels that touch, corners included; 0 is unmarked."""
    parent, runs, above = [0], [], []

    def root(label):
        while parent[label] != label:
            parent[label] = parent[parent[label]]
            label = parent[label]
        return label

    for y, row in enumerate(marked):
        edges = np.flatnonzero(np.diff(np.concatenate(([0], row.astype(np.int8), [0]))))
        here = []
        for start, end in zip(edges[::2].tolist(), edges[1::2].tolist()):
            label = len(parent)
            parent.append(label)
            for left, right, other in above:
                if left <= end and start <= right:
                    parent[root(other)] = root(label)
            here.append((start, end, label))
        runs += [(y, *run) for run in here]
        above = here
    numbers, labels = {}, np.zeros(marked.shape, int)
    for y, start, end, label in runs:
        labels[y, start:end] = numbers.setdefault(root(label), len(numbers) + 1)
    return labels, len(numbers)


def look(args):
    folder, lines, found, map_file = args
    first = lines[0]
    picture = (folder / f"{first['name']}.jpg").read_bytes()
    letters = np.asarray(Image.open(folder / f"{first['name']}.letters.png"))
    for data, key in ((picture, "picture_sha"), (letters.tobytes(), "letters_sha")):
        assert hashlib.sha256(data).hexdigest()[:16] == first[key], f"not the same set: {first['name']}"

    size, (map_width, map_height) = found["size"], found["input"]
    chance = np.fromfile(map_file, np.float32).astype(float).reshape(map_height, map_width)
    labels, count = join(chance > SHAPE)
    # The label under each image pixel.
    down = ((np.arange(size[1]) + 0.5) * map_height / size[1]).astype(int)
    across = ((np.arange(size[0]) + 0.5) * map_width / size[0]).astype(int)
    grown, kept = [], np.zeros(count + 1, bool)
    for label in range(1, count + 1):
        rows, columns = np.nonzero(labels == label)
        left, top, right, bottom = columns.min(), rows.min(), columns.max() + 1, rows.max() + 1
        w, h = right - left, bottom - top
        if chance[rows, columns].mean() >= SCORE and w >= 2 and h >= 2:
            kept[label] = True
            more = w * h * UNCLIP / (2 * (w + h))
            x0, y0 = max(0, left - more), max(0, top - more)
            x1, y1 = min(map_width, right + more), min(map_height, bottom + more)
            sx, sy = size[0] / map_width, size[1] / map_height
            grown.append((x0 * sx, y0 * sy, (x1 - x0) * sx, (y1 - y0) * sy))
    under = labels[np.ix_(down, across)]
    under = np.where(kept[under], under, 0)

    owned = np.stack([np.bincount(under[letters == i + 1], minlength=count + 1) for i in range(len(lines))])
    owned[:, 0] = 0
    owner = np.where(owned.sum(0) > 0, owned.argmax(0), -1)
    boxes = [page_box(box, size) for box in found["boxes"]]
    results = []
    for i, line in enumerate(lines):
        total = int(line["letter_pixels"])
        shares = [
            float((letters[y : y + h, x : x + w] == i + 1).sum()) / total for x, y, w, h in boxes
        ]
        best = int(np.argmax(shares)) if shares else -1
        share = shares[best] if shares else 0.0
        results.append(
            line
            | {
                "found": share >= 0.5,
                "box": best if share >= 0.5 else None,
                "coverage": share,
                "shape_share": owned[i].sum() / total,
                "shapes": int((owner == i).sum()),
                "boxes_on_it": sum(s > 0.02 for s in shares),
            }
        )
    # A check of this script: with one box per shape, both must give the same boxes.
    checked = None
    if len(grown) == len(found["boxes"]) == 1:
        box = found["boxes"][0]
        checked = max(abs(a - box[k]) for a, k in zip(grown[0], ("x", "y", "width", "height")))
    extra = sum(1 for x, y, w, h in boxes if not letters[y : y + h, x : x + w].any())
    return results, checked, extra


def summary(title, lines, key):
    print(f"{title}: lines, missed, under half in shapes, shapes per line (mean, most), box coverage % (lowest, under 98)")
    groups = defaultdict(list)
    for line in lines:
        groups[line[key]].append(line)
    for name, part in groups.items():
        covered = [100 * line["coverage"] for line in part if line["found"]]
        shapes = [line["shapes"] for line in part]
        print(
            f"  {name:>6}: {len(part):3} {sum(not p['found'] for p in part):3} "
            f"{sum(p['shape_share'] < 0.5 for p in part):3}   {np.mean(shapes):.2f} {max(shapes)}   "
            + (f"{min(covered):.2f} {sum(c < 98 for c in covered)}" if covered else "-")
        )


def main():
    if sys.argv[1] == "--jobs":
        return write_jobs(Path(sys.argv[2]), sys.argv[3], Path(sys.argv[4]), int(sys.argv[5]))
    folder, truth, run = Path(sys.argv[1]), load(sys.argv[2]), Path(sys.argv[3])
    found = {}
    for file in sorted(run.glob("part-*/results.json")):
        for result in json.loads(file.read_text()):
            found[result["image"]] = result, file.parent / f"{result['image']}-today.f32"
    assert found.keys() == truth.keys(), "the run does not hold the whole set"
    jobs = [(folder, lines, *found[name]) for name, lines in truth.items()]
    with ProcessPoolExecutor() as pool:
        pictures = list(pool.map(look, jobs, chunksize=4))
    lines = [line for part, _, _ in pictures for line in part]
    (run / "lines.json").write_text(json.dumps(lines, indent=1, default=float))
    checks = [checked for _, checked, _ in pictures if checked is not None]
    print(f"one-shape pictures checked against the app's box: {len(checks)}, largest difference {max(checks):.6f} px")

    judged = [line for line in lines if line["judged"] == "yes"]
    slanted = [line for line in judged if 7 <= abs(int(line["angle"])) <= 70]
    level = [line for line in judged if line["group"] == "one" and line["angle"] == "0"]
    missed = sum(not line["found"] for line in slanted)
    print(f"slanted lines missed: {missed} of {len(slanted)} (stop above {len(slanted) // 4})")
    good = [line["coverage"] for line in level if line["found"]]
    print(
        f"level pictures: {len(level)}, found {len(good)}, at least 98% covered {sum(c >= 0.98 for c in good)}, "
        f"lowest {100 * min(good):.2f}%"
    )
    summary("By angle", judged, "angle")
    for key in ("group", "font", "height", "contrast", "place"):
        summary(f"Slanted, by {key}", slanted, key)
    summary("Reported only", [line for line in lines if line["judged"] == "no"], "group")
    pairs = defaultdict(list)
    for part, _, _ in pictures:
        if len(part) == 2:
            shared = part[0]["box"] is not None and part[0]["box"] == part[1]["box"]
            pairs[part[0]["group"], abs(int(part[1]["angle"]))].append(shared)
    print("two-line pictures where one box holds both lines:", {f"{g} {a}": f"{sum(s)} of {len(s)}" for (g, a), s in pairs.items()})
    print("boxes that hold no letter:", sum(extra for _, _, extra in pictures))


if __name__ == "__main__":
    main()
