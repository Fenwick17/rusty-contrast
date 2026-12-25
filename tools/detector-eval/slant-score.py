"""Judge "Turned boxes from Find text" in docs/DETECTOR-EVAL.md, rule by rule.

Usage: python3 slant-score.py --list <output.json> <job.json>=<run folder> ... [truth file]
       python3 slant-score.py same <list.json> <answers.json>
       python3 slant-score.py variety <list.json> <answers.json> <cases.json>
       python3 slant-score.py slant <list.json> <answers.json> <picture folder> <truth file>
Run from the repository root. --list joins the job files of node/thin_text.mjs with what
it wrote, for `cargo eval-detect --turned-boxes <output.json> <answers.json>`. "same" is
rule 1, "variety" the level files of rule 2, and "slant" the rest. Thresholds: 0 is today.
Needs Pillow and NumPy.
"""

import csv
import json
import math
import sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

CHOICES = (5,)


def write_list(args):
    colours = {}
    if args[-1].endswith(".csv"):
        colours = {line["name"]: line["colour"] for line in csv.DictReader(open(args.pop()))}
    pictures = []
    for pair in args[1:]:
        job, run = map(Path, pair.split("="))
        paths = {image["name"]: image["path"] for image in json.loads(job.read_text())["images"]}
        for result in json.loads((run / "results.json").read_text()):
            name = result["image"]
            pictures.append(
                {
                    "name": name,
                    "path": paths[name],
                    "map": str((run / f"{name}-today.f32").resolve()),
                    "input": result["input"],
                    "boxes": result["boxes"],
                    "colour": colours.get(name),
                }
            )
    Path(args[0]).write_text(json.dumps(pictures))
    print(len(pictures), "pictures")


def read_answers(file):
    answers = defaultdict(dict)
    for answer in json.loads(Path(file).read_text()):
        answers[answer["name"]][int(answer["threshold"])] = answer
    return answers


def differing(answers, names, choice):
    """The pictures whose boxes, colours or verdicts are not the same as today's."""
    keys = ("json", "boxes")
    return [n for n in names if any(answers[n][choice][k] != answers[n][0][k] for k in keys)]


def check_app(answers, listed):
    app = {picture["name"]: picture["boxes"] for picture in json.loads(Path(listed).read_text())}
    off = [name for name, answer in answers.items() if json.loads(answer[0]["json"]) != app[name]]
    print(f"{len(answers)} pictures; today's boxes not exactly the app's own: {off or 'none'}")


def same(answers):
    boxes = sum(len(answer[0]["boxes"]) for answer in answers.values())
    for choice in CHOICES:
        print(f"rule 1, threshold {choice}: {boxes} boxes, not identical: {differing(answers, answers, choice) or 'none'}")


def variety(answers, cases):
    ways = {case["name"]: case["direction"] for case in json.loads(Path(cases).read_text())}
    groups = defaultdict(list)
    for name in answers:
        groups[ways[name.rsplit(".", 1)[0]]].append(name)
    for choice in CHOICES:
        level = groups["level"]
        print(f"rule 2, threshold {choice}: {len(level)} level files, not identical: {differing(answers, level, choice) or 'none'}")
        for way, names in groups.items():
            angles = Counter(b["box"].get("angle", 0) for n in names for b in answers[n][choice]["boxes"])
            print(f"  {way:8} {len(names):3} files, {len(differing(answers, names, choice)):3} changed, angles {dict(angles)}")


def page_box(box, size):
    """The page's rounding (clampArea in web/state.js)."""
    w, h = (min(max(1, math.floor(box[k] + 0.5)), s) for k, s in zip(("width", "height"), size))
    x = min(max(0, math.floor(box["x"] + 0.5)), size[0] - w)
    y = min(max(0, math.floor(box["y"] + 0.5)), size[1] - h)
    return x, y, w, h, box.get("angle", 0)


def corners(area):
    x, y, w, h, angle = area
    c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
    u, v = np.array([-w, w, w, -w]) / 2, np.array([-h, -h, h, h]) / 2
    return x + w / 2 + c * u - s * v, y + h / 2 + s * u + c * v


def overlap(a, b):
    """The page's overlap rule: separating axes, where touching is no overlap."""
    for angle in (a[4], a[4] + 90, b[4], b[4] + 90):
        c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
        one, two = (c * x + s * y for x, y in (corners(a), corners(b)))
        if one.max() - two.min() <= 1e-9 or two.max() - one.min() <= 1e-9:
            return False
    return True


def held(area, points):
    """Which letter pixels have their centre in the box."""
    x, y, w, h, angle = area
    c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
    dx, dy = points[0] + 0.5 - x - w / 2, points[1] + 0.5 - y - h / 2
    return (np.abs(c * dx + s * dy) <= w / 2 + 1e-9) & (np.abs(c * dy - s * dx) <= h / 2 + 1e-9)


def off_by(angle, truth):
    """Degrees between two directions of a line, which is the same after half a turn."""
    return abs((angle - truth + 90) % 180 - 90)


def letters_angle(columns, rows):
    """The long side's direction of the smallest rectangle round some pixels, to 0.1 degree."""
    outer = []
    for row in np.unique(rows):
        part = columns[rows == row]
        outer += [(x, y) for x in (part.min(), part.max() + 1) for y in (row, row + 1)]
    x, y = np.array(outer, float).T
    angles = np.arange(-899, 901) / 10
    t = np.radians(angles)[:, None]
    along = np.ptp(np.cos(t) * x + np.sin(t) * y, axis=1)
    down = np.ptp(np.cos(t) * y - np.sin(t) * x, axis=1)
    return float(angles[np.where(along >= down, along * down, np.inf).argmin()])


def off_range(angle, first, second):
    """Degrees outside the range between two directions, the short way round."""
    turn = (second - first + 90) % 180 - 90
    at = (angle - first + 90) % 180 - 90
    least, most = min(0, turn), max(0, turn)
    return max(least - at, at - most, 0)


def self_check():
    """Hand-worked: a bar on the 3-4-5 slope, and ranges."""
    y, x = np.mgrid[0:300, 0:400]
    bar = (abs(3 * (x - 200) - 4 * (y - 150)) <= 50) & (abs(4 * (x - 200) + 3 * (y - 150)) <= 500)
    assert abs(letters_angle(*np.nonzero(bar)[::-1]) - 36.87) < 0.5
    for angle, first, second, off in (
        (12, 10, 14, 0), (14, 10, 14, 0), (9, 10, 14, 1), (17, 10, 14, 3), (12, 14, 10, 0),
        (17, 14, 10, 3), (-89, 88, -88, 0), (85, 88, -88, 3), (-85, 88, -88, 3), (7, 5, 5, 2),
    ):
        assert off_range(angle, first, second) == off, (angle, first, second)


def look(args):
    folder, lines, answers = args
    letters = np.asarray(Image.open(folder / f"{lines[0]['name']}.letters.png"))
    size = letters.shape[1], letters.shape[0]
    points = [np.nonzero(letters == i + 1)[::-1] for i in range(len(lines))]
    result = {}
    for choice, answer in answers.items():
        areas = [page_box(b["box"], size) for b in answer["boxes"]]
        skipped, kept = 0, []
        for area in areas:
            if any(overlap(area, other) for other in kept):
                skipped += 1
            else:
                kept.append(area)
        shares = [[float(held(a, p).mean()) for a in areas] for p in points]
        # Turned boxes in the picture with room, to tell which ones did not fit.
        roomy = [(b["x"], b["y"], b["width"], b["height"], b["angle"]) for b in answer["with_room"] if b.get("angle")]
        found = []
        for line, share, where in zip(lines, shares, points):
            best = int(np.argmax(share)) if share else -1
            is_found = best >= 0 and share[best] >= 0.5
            angle = int(line["angle"] or 0)
            leans = letters_angle(*where) if line["font"] == "script" and line["group"] != "arch" else angle
            entry = {**line, "leans": leans, "box": best if is_found else None, "coverage": share[best] if share else 0.0}
            entry["fits_not"] = not (is_found and areas[best][4]) and any(held(a, where).mean() >= 0.5 for a in roomy)
            if is_found:
                box = answer["boxes"][best]
                entry |= {
                    "turned": bool(areas[best][4]),
                    "got": areas[best][4],
                    "off": round(off_range(areas[best][4], angle, leans), 1),
                    "area": areas[best][2] * areas[best][3],
                    "typed": box["typed"],
                    "answer": box["estimated"]["answer"],
                    "estimated": (box["estimated"]["verdict"] or {}).get("status"),
                }
            found.append(entry)
        both = len(lines) == 2 and any(a >= 0.5 and b >= 0.5 for a, b in zip(*shares))
        result[choice] = {
            "lines": found, "skipped": skipped, "both": both, "ms": answer["milliseconds"],
            "sizes": [a for a in areas],
        }
    return result


def rate(good, whole):
    return f"{good} of {whole} ({100 * good / whole:.1f}%)" if whole else "none"


def by(lines, keys, count):
    for key in keys:
        parts = defaultdict(list)
        for line in lines:
            parts[line[key]].append(line)
        print(f"    by {key}: " + "; ".join(f"{k} {count(part)}" for k, part in parts.items()))


def verdict_count(lines, way, right, answer):
    truth = {"PASS": "pass", "FAIL": "fail"}[answer]
    if not right:
        truth = {"pass": "fail", "fail": "pass"}[truth]
    return [i for i, line in enumerate(lines) if line.get(way) == answer.lower() and line["verdict"] == truth]


def judge(choice, pictures, answers):
    new = [line for p in pictures for line in p[choice]["lines"]]
    old = [line for p in pictures for line in p[0]["lines"]]
    judged = [i for i, line in enumerate(new) if line["judged"] == "yes"]
    now, was = [new[i] for i in judged], [old[i] for i in judged]
    print(f"\nTHRESHOLD {choice}")
    straight = [line["name"] for line in now if line["group"] == "one" and abs(int(line["angle"])) in (0, 90)]
    print(f"  rule 2: {len(straight)} pictures at 0 and 90, not identical: {differing(answers, straight, choice) or 'none'}")

    slanted = [line for line in now if 7 <= abs(int(line["angle"])) <= 70]
    turned = [line for line in slanted if line.get("turned")]
    for font in dict.fromkeys(line["font"] for line in slanted):
        part = [line for line in turned if line["font"] == font]
        off = [line["off"] for line in part]
        print(f"  rule 3a, {font}: within 2 degrees {rate(sum(o <= 2 for o in off), len(off))}, most {max(off)}; over 2 {[(p['name'], p['got'], p['leans']) for p in part if p['off'] > 2] or 'none'}")
    left_out = [line for line in slanted if line["fits_not"]]
    able = [line for line in slanted if line["box"] is not None and not line["fits_not"]]
    print(f"  rule 3b: turned {rate(sum(line['turned'] for line in able), len(able))}; left out because they do not fit: {len(left_out)}")
    small = [(line, today) for line, today in zip(now, was) if abs(int(line["angle"])) in (3, 4)]
    bad = [line["name"] for line, today in small if line.get("got") and line["off"] > 2]
    other = [line["name"] for line, today in small if not line.get("got") and line.get("area") != today.get("area")]
    print(f"  rule 3c: {len(small)} lines at 3 or 4, turned {sum(bool(line.get('turned')) for line, _ in small)}, wrong {bad + other or 'none'}")
    boxes = [line for line in now if line.get("turned")]
    cover = [line["coverage"] for line in boxes]
    print(f"  rule 4: at least 98% covered {rate(sum(c >= 0.98 for c in cover), len(cover))}, lowest {100 * min(cover):.2f}%")
    lost = [line["name"] for line, today in zip(now, was) if today["box"] is not None and line["box"] is None]
    judged_pictures = [p for p in pictures if p[0]["lines"][0]["judged"] == "yes"]
    joined = [p[0]["lines"][0]["name"] for p in judged_pictures if p[choice]["both"] and not p[0]["both"]]
    print(
        f"  rule 5: lines lost {lost or 'none'}; boxes on two lines {sum(p[choice]['both'] for p in judged_pictures)} "
        f"(today {sum(p[0]['both'] for p in judged_pictures)}), new {joined or 'none'}; skipped by the page "
        f"{sum(p[choice]['skipped'] for p in judged_pictures)} (today {sum(p[0]['skipped'] for p in judged_pictures)})"
    )
    for way in ("typed", "estimated"):
        parts = []
        for right, answer in ((False, "PASS"), (False, "FAIL"), (True, "PASS"), (True, "FAIL")):
            a, b = verdict_count(now, way, right, answer), verdict_count(was, way, right, answer)
            text = f"{'right' if right else 'wrong'} {answer} {len(b)} to {len(a)}"
            if not right:
                text += f" (new {[now[i]['name'] for i in a if i not in b] or 0})"
            parts.append(text)
        rest = Counter(str(line.get(way)) for line in now)
        print(f"  rules 6 and 7, {way}: {'; '.join(parts)}; all {dict(rest)}")

    print("  REPORTED")
    script = [line for line in turned if line["font"] == "script"]
    for title, off in (
        ("the drawn angle alone", [off_by(line["got"], int(line["angle"])) for line in script]),
        ("the letters' angle alone", [round(off_by(line["got"], line["leans"]), 1) for line in script]),
        ("width of the range", [round(off_by(line["leans"], int(line["angle"])), 1) for line in script]),
    ):
        print(f"    script, {title}: up to 2 on {rate(sum(o <= 2 for o in off), len(off))}, median {np.median(off):.1f}, most {max(off):.1f}")
    keys = ("angle", "font", "height", "contrast", "group")
    print("    slanted lines turned, and lowest coverage of the turned boxes")
    by(now, keys, lambda part: f"{sum(bool(p.get('turned')) for p in part)}/{len(part)} {100 * min([p['coverage'] for p in part if p.get('turned')] or [math.nan]):.1f}")
    missed = Counter(line["angle"] for line in now if line["box"] is None)
    print(f"    missed by angle {dict(missed) or 'none'}; do not fit, all lines {[line['name'] for line in new if line['fits_not']] or 'none'}")
    share = defaultdict(list)
    for line, today in zip(now, was):
        if line.get("turned") and today["box"] is not None:
            share[abs(int(line["angle"]))].append(line["area"] / today["area"])
    print("    area against today's box, median by slant:", {a: round(float(np.median(s)), 2) for a, s in sorted(share.items())})
    for title, lines in (("today", was), ("now", now)):
        print(f"    colour answers {title}: {dict(Counter(line.get('answer') for line in lines))}")
    for line, today in zip(new, old):
        if line["judged"] == "no":
            name = line["name"]
            print(f"    {name}: angle {line.get('got')}, covers {100 * line['coverage']:.1f}%, {line.get('typed')}/{line.get('estimated')}, today {100 * today['coverage']:.1f}% {today.get('typed')}/{today.get('estimated')}")
    times = [[p[c]["ms"] for p in pictures] for c in (0, choice)]
    print("    box step, ms per picture, median and most: today", *(f"{np.median(t):.2f} {max(t):.2f}{'; now' if i == 0 else ''}" for i, t in enumerate(times)))


def main():
    way, args = sys.argv[1], sys.argv[2:]
    self_check()
    if way == "--list":
        return write_list(args)
    listed, args = args[0], args[1:]
    answers = read_answers(args[0])
    check_app(answers, listed)
    if way == "same":
        return same(answers)
    if way == "variety":
        return variety(answers, args[1])
    groups = defaultdict(list)
    for line in csv.DictReader(open(args[2])):
        groups[line["name"]].append(line)
    assert groups.keys() == answers.keys(), "the answers do not hold the whole set"
    with ProcessPoolExecutor() as pool:
        jobs = [(Path(args[1]), lines, answers[name]) for name, lines in groups.items()]
        pictures = list(pool.map(look, jobs, chunksize=4))
    Path(args[0]).with_suffix(".lines.json").write_text(json.dumps(pictures, indent=1, default=float))
    for choice in CHOICES:
        judge(choice, pictures, answers)


if __name__ == "__main__":
    main()
