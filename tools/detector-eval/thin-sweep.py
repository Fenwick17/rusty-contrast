"""Strokes, fill and detector maps for docs/THIN-SWEEP.md.

Usage: python3 thin-sweep.py --jobs <folder> | (nothing)
Run from the repository root, after `cargo eval-detect --thin-sweep <folder>`, which
makes the boxes. --jobs writes the job for node/thin_text.mjs; without it the results
are added up. Needs NumPy. The definitions are those of thin-text.py.
"""

import importlib.util
import json
import sys
from pathlib import Path

import numpy as np

spec = importlib.util.spec_from_file_location("thin_text", Path(__file__).with_name("thin-text.py"))
thin = importlib.util.module_from_spec(spec)
spec.loader.exec_module(thin)

OUT = Path("target/detector-eval/thin-sweep")
FILL = np.array((0, 0, 0))


def jobs(folder, sweep):
    images = [{"name": i["image"], "path": str(Path(folder).resolve() / f"sweep-{i['image']}.jpg"),
               "areas": [b["area"] for b in i["boxes"]], "truth": "#000000"} for i in sweep]
    OUT.mkdir(parents=True, exist_ok=True)
    runs = [{"name": "960", "long": 960}]
    (OUT / "job.json").write_text(json.dumps({"images": images, "runs": runs, "repeats": 1, "dump": True}))


def fill(part):
    """Share of the line's box that is within 12 of the text colour, as the solid-colour estimate counts it."""
    mask = (np.abs(part - FILL) <= 12).all(-1)
    shapes = [c for c in thin.components(mask, mask * 1.0) if c[3] - c[1] >= 6 and c[4] >= 8]
    if not shapes:
        return 0.0
    wide = max(c[2] for c in shapes) - min(c[0] for c in shapes)
    high = max(c[3] for c in shapes) - min(c[1] for c in shapes)
    return 100 * sum(c[4] for c in shapes) / (wide * high)


def report(sweep):
    results = {r["image"]: r for r in json.loads((OUT / "shipped/results.json").read_text())}
    pages = {e["image"]: e["estimates"] for e in json.loads((OUT / "shipped/estimates.json").read_text())}
    for image in sweep:
        name, (x, y, w, h), found = image["image"], image["text_box"], results[image["image"]]
        full = thin.picture(OUT / "shipped" / f"{name}.rgba", *found["size"])
        upright, level = thin.both_ways(full[y - 12 : y + h + 12, x - 12 : x + w + 12], FILL)
        width = [f"{np.median([s[0] for s in way]):.2f} (n {len(way)}, ink {np.median([s[1] for s in way]):.2f})"
                 if way else "none" for way in (upright, level)]
        print(f"{name}: text {w}x{h}; stroke upright {width[0]}, level {width[1]}")
        wide, high = found["input"]
        prob = np.fromfile(OUT / "shipped" / f"{name}-960.f32", np.float32).reshape(high, wide)
        sx, sy = wide / found["size"][0], high / found["size"][1]
        x0, y0, x1, y1 = int(x * sx), int(y * sy), int((x + w) * sx), int((y + h) * sy)
        parts = [(int(p[4]), round(float(p[5]), 3)) for p in thin.components(prob > thin.PIXEL, prob)]
        inside = prob[y0:y1, x0:x1]
        share, _ = thin.covered((x, y, w, h), found["boxes"])
        rounded = [[round(b[k], 1) for k in ("x", "y", "width", "height")] for b in found["boxes"]]
        print(f"  map max {inside.max():.3f} mean {inside.mean():.3f}; parts (cells, mean) {parts};"
              f" covered {100 * share:.0f}%; boxes {rounded}")
        for box, page in zip(image["boxes"], pages[name]):
            ax, ay, aw, ah = box["area"]
            e = box["estimate"]
            print(f"  {box['name']} {box['area']}: {e['confidence']} {e['colour']} {e['suggestions']}; page"
                  f" {page['confidence']} {page['colour']}; place {e['place']} share {e['share_pct']:.2f}%,"
                  f" fill {fill(full[ay : ay + ah, ax : ax + aw].astype(int)):.2f}%")


if __name__ == "__main__":
    sweep = json.loads(Path("target/detector-eval/thin-sweep.json").read_text())
    if "--jobs" in sys.argv:
        jobs(sys.argv[sys.argv.index("--jobs") + 1], sweep)
    else:
        report(sweep)
