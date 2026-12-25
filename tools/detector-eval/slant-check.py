"""Check the drawn slanted pictures against their truth, from the saved pixels only.

Usage: python3 slant-check.py <picture folder> <truth file>
A pixel is a letter when it is at least halfway from the clean background to the text
colour. The angle is the one at which the letters fall into the sharpest rows. Neither
uses the drawing script or its letter maps. The angle is not read from arches or from
"short words only" pictures, which are too short to have clear rows.
"""

import csv
import sys
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image


def pixels(path):
    return np.asarray(Image.open(path).convert("RGB"), float)


def sharpest(rows, columns):
    """The angle, clockwise on screen, over -90 and up to 90, to a quarter of a degree."""
    x, y = columns - columns.mean(), rows - rows.mean()

    def sharpness(angle):
        t = np.radians(angle)
        across = np.floor(y * np.cos(t) - x * np.sin(t)).astype(int)
        return float((np.bincount(across - across.min()).astype(float) ** 2).sum())

    rough = max(np.arange(-89, 91, 1.0), key=sharpness)
    best = max(np.arange(rough - 1, rough + 1.25, 0.25), key=sharpness)
    return best - 180 if best > 90 else best


def check(args):
    folder, lines = args
    first = lines[0]
    picture = pixels(folder / f"{first['name']}.jpg")
    behind = pixels(folder / f"background-{first['place']}.png")
    colour = np.array([int(first["colour"][i : i + 2], 16) for i in (1, 3, 5)], float)
    way = colour - behind
    letter = ((picture - behind) * way).sum(2) >= 0.5 * (way**2).sum(2)
    wanted = sum(int(line["letter_pixels"]) for line in lines)
    count = 100 * (int(letter.sum()) / wanted - 1)
    angles = []
    for line in lines:
        if first["group"] in ("arch", "short"):
            continue
        part = letter
        if first["group"] == "different":
            part = np.zeros_like(letter)
            window = np.s_[
                int(line["top"]) : int(line["bottom"]), int(line["left"]) : int(line["right"])
            ]
            part[window] = letter[window]
        off = sharpest(*np.nonzero(part)) - float(line["angle"])
        angles.append((off + 90) % 180 - 90)
        if first["group"] == "parallel":
            break  # both lines were read together
    return first["name"], count, angles


def main():
    folder, groups = Path(sys.argv[1]), defaultdict(list)
    for line in csv.DictReader(open(sys.argv[2])):
        groups[line["name"]].append(line)
    with ProcessPoolExecutor() as pool:
        found = list(pool.map(check, [(folder, lines) for lines in groups.values()], chunksize=4))
    counts = np.array([count for _, count, _ in found])
    offs = np.array([off for _, _, angles in found for off in angles])
    print(len(found), "pictures; letter pixels against the truth, %:")
    print(f"  mean {counts.mean():+.2f}, lowest {counts.min():+.2f}, highest {counts.max():+.2f}")
    print(len(offs), "angles; difference from the truth, degrees:")
    print(f"  mean {offs.mean():+.3f}, lowest {offs.min():+.2f}, highest {offs.max():+.2f}")
    for name, count, angles in found:
        if abs(count) > 3 or any(abs(off) > 1 for off in angles):
            print("  look at", name, f"{count:+.2f}%", angles)


if __name__ == "__main__":
    main()
