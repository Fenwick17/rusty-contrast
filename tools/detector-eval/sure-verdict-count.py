"""Tables for docs/SURE-VERDICT-COUNT.md from the files of `cargo eval-detect --sure-count`.

Usage: python3 sure-verdict-count.py <conditions|changes|heights|neighbour|gradient|first_words|left> [set ...]
Run from the repository root. The conditions and their numbers are those of section 3 of
docs/SURE-VERDICT-DESIGN.md. Nothing here is a choice.
"""

import json
import statistics
import sys
from collections import Counter
from pathlib import Path

FOLDER = Path("target/detector-eval/sure-count")
SETS = (
    "audit corpus gradient-dev gradient-held-out gradient-large-held-out neighbour-dev patch-dev "
    "patch-held-out shadow-dev shadow-held-out sky-dev sky-held-out steep-dev steep-final "
    "steep-held-out text-variety"
).split()
KINDS = ("right PASS", "right FAIL", "wrong PASS", "wrong FAIL")
SMALLER = ("box in 6%", "box in 12%")


def kind(row):
    """The verdict next to the truth. The corpus has no truth, so it counts as right."""
    if row["status"] not in ("pass", "fail"):
        return None
    fails = row["status"] == "fail"
    right = row["truth_fails"] is None or row["truth_fails"] == fails
    return f"{'right' if right else 'wrong'} {row['status'].upper()}"


def is_apart(row):
    """Text with an outline, shadow or glow has no true verdict."""
    return row["set"].startswith("shadow") and row["group"] != "plain"


def is_exact(row):
    return (
        row["given"] == "typed"
        and row["flat_background"] >= 0.95
        and row["text_at_colour"] >= 0.20
    )


def side(share):
    return "fail" if share > 5 else "pass"


def survives(row, change):
    """Whether the result stays on its side after a change (condition 5)."""
    if change["status"] in ("pass", "fail"):
        return change["status"] == row["status"]
    return (
        row["status"] == "pass"
        and change["text_share_only"]
        and change["name"] in SMALLER
        and side(change["failing_pct"]) == "pass"
    )


def colour_changes_hold(row):
    return all(side(share) == row["status"] for share in row["failing_pct_shifted"])


def risks(row):
    """The known risks of condition 7 that this row has."""
    found = []
    fails = row["status"] == "fail"
    if row["neighbour"] == "Mostly" or (row["neighbour"] == "Beside" and fails):
        found.append("cut letters")
    if max(row["strips"]) >= 0.40:
        found.append("off-centre")
    if row["mixed"]:
        found.append("mixed colours")
    if row["looks_outlined"] and row["given"] != "gradient":
        found.append("outlined")
    return found


def not_clear(row):
    if row["given"] == "gradient":
        # The typed gradient was matched, or there would be no PASS or FAIL.
        return row["rejected"]
    return not row["separated"] or row["rejected"] or not row["holds"]


def tests(row):
    """Which conditions stop this row: number -> bool, or None when it was not run."""
    fails, share = row["status"] == "fail", row["failing_pct"]
    again = [c for c in row["changes"] if not c["name"].startswith("edge")]
    edges = [c for c in row["changes"] if c["name"].startswith("edge")]
    fast = not all(survives(row, c) for c in edges) or (
        not is_exact(row) and not colour_changes_hold(row)
    )
    return {
        "1": (not all(c["same_colour"] for c in again)) if again else None,
        "2": not_clear(row),
        "3": share < (30 if row["gradient"] else 10) if fails else share > 3,
        "4": fails and not row["gradient"] and row["failing_pct_one_colour"] < 10,
        "5": (fast or not all(survives(row, c) for c in again)) if again else (fast or None),
        "6": row["tallest"] < 18,
        "7": bool(risks(row)),
    }


def load(sets):
    for name in sets:
        path = FOLDER / f"{name}.json"
        if path.exists():
            yield name, json.loads(path.read_text())
        else:
            print("not run:", name)


def groups(rows):
    """Rows to judge, by how the colour is given. Hidden letters and outlines are apart."""
    out = {}
    for row in rows:
        if kind(row) and "route" in row:
            apart = " outlined" if is_apart(row) else " hidden" if row["hidden"] else ""
            out.setdefault(row["given"] + apart, []).append(row)
    return out


def share(part, whole):
    return f"{part} of {whole}" if whole else "-"


def conditions(sets):
    total = Counter()
    head = "  1    2    3    4    5    6    7"
    print(f"{'set, colour, verdict':46} today {head} | all but 1, 5 | sure, of those fully run")
    for name, rows in load(sets):
        for given, judged in sorted(groups(rows).items()):
            for which in KINDS:
                own = [r for r in judged if kind(r) == which]
                if not own:
                    continue
                stops = [tests(r) for r in own]
                full = [s for s in stops if s["1"] is not None]
                counts = [sum(s[k] is True for s in (full if k in "15" else stops)) for k in "1234567"]
                quick = sum(not any(s[k] for k in "23467") for s in stops)
                sure = sum(not any(s.values()) for s in full)
                total[given, which, "today"] += len(own)
                total[given, which, "quick"] += quick
                total[given, which, "full"] += len(full)
                total[given, which, "sure"] += sure
                print(
                    f"{name + ', ' + given + ', ' + which:46} {len(own):5} "
                    + " ".join(f"{c:4}" for c in counts)
                    + f" | {quick:12} | {share(sure, len(full))}"
                )
    print("\nall sets but the audit, which is a part of the others, and the corpus" if len(sets) > 2 else "")
    for given, which in sorted({key[:2] for key in total}):
        t = {k: total[given, which, k] for k in ("today", "quick", "full", "sure")}
        print(f"{given + ', ' + which:32} today {t['today']:6} left by 2 3 4 6 7: {t['quick']:6}  sure {t['sure']} of {t['full']}")


def changes(sets):
    """How many verdicts each change turns, and what is stopped by nothing else."""
    turned, alone, ran = Counter(), Counter(), Counter()
    for _, rows in load(sets):
        for given, judged in groups(rows).items():
            for row in judged:
                stops = tests(row)
                if stops["1"] is None:
                    continue
                key = (given, kind(row))
                ran[key] += 1
                names = [c["name"] for c in row["changes"] if not survives(row, c) or not c["same_colour"]]
                if not is_exact(row):
                    names += [f"colour {s}8" for s, x in zip("+-", row["failing_pct_shifted"]) if side(x) != row["status"]]
                turned.update((key, n) for n in names)
                only = [k for k, v in stops.items() if v]
                if len(only) == 1:
                    alone[key, only[0]] += 1
    for key in sorted(ran):
        print(*key, "ran", ran[key])
        print("   turned by", {n: c for (k, n), c in sorted(turned.items()) if k == key})
        print("   stopped by one condition only", {n: c for (k, n), c in sorted(alone.items()) if k == key})


BANDS = ((0, 10, "under 10"), (10, 14, "10 to 13"), (14, 18, "14 to 17"), (18, 10**6, "18 and over"))


def heights(sets):
    """Typed colours on a clean flat background, by the tallest letter found."""
    table, near, true_shares = {}, Counter(), Counter()
    for _, rows in load(sets):
        for row in rows:
            if row["given"] != "typed" or is_apart(row) or "route" not in row or row["flat_background"] < 0.95:
                continue
            band = next(name for low, high, name in BANDS if low <= row["tallest"] < high)
            key = (band, row["file"], "hidden" if row["hidden"] else "")
            what = kind(row) or "can't confirm"
            near[band, row["file"], "all"] += 1
            if row["text_at_colour"] < 0.20:
                near[band, row["file"], "missed"] += 1
                key = (band, row["file"], "20% test missed")
            table.setdefault(key, Counter())[what] += 1
            true_shares[band, row["truth_fails"]] += 1
    columns = (*KINDS, "can't confirm")
    print(f"{'':42}" + "".join(f"{c:>14}" for c in columns))
    for key in sorted(table, key=lambda k: ([b[2] for b in BANDS].index(k[0]), k[1:])):
        print(f"{', '.join(k for k in key if k):42}" + "".join(f"{table[key][c]:14}" for c in columns))
    print("20% test missed:", {k[:2]: f"{near[*k[:2], 'missed']} of {near[k]}" for k in near if k[2] == "all"})


def neighbour(sets):
    """Row 8 of the design: why a strong line next to a faint one still fails."""
    for name, rows in load(["neighbour-dev"]):
        for given in ("estimated", "typed"):
            for group in ("faint by strong", "strong by faint", "strong by strong"):
                own = [r for r in rows if r["group"] == group and r["given"] == given]
                wrong = [r for r in own if (kind(r) or "").startswith("wrong")]
                left = [r for r in wrong if "cut letters" not in risks(r)]
                print(f"\n{given}, {group}: {len(own)} checks, wrong {len(wrong)}, left after the cut letters check {len(left)}")
                if not left:
                    continue
                t = [r["trace"] for r in left]
                print("  by box", dict(Counter(r["box"] for r in left)), "spacing", dict(Counter(r["fill"] for r in left)))
                print("  by size", dict(Counter(r["size"] for r in left)), "file", dict(Counter(r["file"] for r in left)))
                print("  the colour is the other line's:", sum(x["colour_is_other"] for x in t))
                print("  failing pixels compared with the other line's colour:", describe([100 * x["failing_by_other"] / max(1, x["failing"]) for x in t]))
                print("  text pixels of the other line, % of the text:", describe([100 * x["text_of_other"] / max(1, x["text"]) for x in t]))
                print("  measured pixels next to the other line, %:", describe([100 * x["measured_by_other"] / x["measured"] for x in t]))
                print("  failing share, %:", describe([r["failing_pct"] for r in left]))
                whole = sum(x["other_whole"] > 0 for x in t)
                print("  the other line has a part that is not cut:", whole, "; only cut parts:", sum(x["other_whole"] == 0 < x["other_cut"] for x in t), "; no part:", sum(x["other_whole"] + x["other_cut"] == 0 for x in t))
                print("  stopped by another condition:", dict(Counter(k for r in left for k, v in tests(r).items() if v)))
                print("  read as a gradient:", sum(r["gradient"] for r in left), "; as mixed colours:", sum(r["mixed"] for r in left))
                print("  other risks:", dict(Counter(k for r in left for k in risks(r))))
                rest = [r for r in left if not any(tests(r).values())]
                print("  stopped by nothing:", len(rest), "of", len(left), dict(Counter((r["box"], r["fill"], r["size"]) for r in rest)))


def describe(values):
    values = sorted(values)
    return f"least {values[0]:.1f}, median {statistics.median(values):.1f}, most {values[-1]:.1f}"


def gradient(sets):
    """Rows 17 and 18: the wrong FAILs of typed gradients."""
    for name, rows in load(sets):
        wrong = [r for r in rows if r["given"] == "gradient" and kind(r) == "wrong FAIL"]
        if wrong:
            print(name, len(wrong), dict(Counter((r["fill"], r["box"]) for r in wrong)))


def first_words(sets):
    """Row 17: typed gradients on the first word of a fading line. A fill place is 0 at the
    start of the line and 1 at its end, read back from the colour."""
    light, dark = (0xFD, 0xFF, 0xE0), (0x4B, 0x3A, 0x2E)

    def place(colour):
        values = [int(colour[i : i + 2], 16) for i in (1, 3, 5)]
        return sum(a - v for a, v in zip(light, values)) / sum(a - b for a, b in zip(light, dark))

    cases = json.loads(Path("target/detector-eval/gradient-large-held-out/cases.json").read_text())
    whole = {c["name"]: c["area"] for c in cases if c["box"] == "neat"}
    table = []
    for _, rows in load(["first-words"]):
        for row in rows:
            if kind(row) != "wrong FAIL":
                continue
            # A neat box has 8 px round the line, and the box of the word 8 px round the word.
            start, length = whole[row["name"]][0] + 8, whole[row["name"]][2] - 16
            box_end = (row["area"][0] + row["area"][2] - start) / length
            next_word = letters = other = 0
            for colour, (behind, ink) in row["failing_with"].items():
                if place(colour) > box_end:
                    next_word += behind + ink
                else:
                    letters += ink
                    other += behind
            all_failing = next_word + letters + other
            table.append(
                {
                    "failing share": row["failing_pct"],
                    "word ends at": box_end - 8 / length,
                    "colour seen last": place(row["seen"][1]),
                    "% next word's colour": 100 * next_word / all_failing,
                    "% own letters as background": 100 * letters / all_failing,
                    "% other": 100 * other / all_failing,
                    "share without next word": 100 * (letters + other) / row["background"],
                    "share without both": 100 * other / row["background"],
                }
            )
    print(len(table), "wrong FAILs")
    for name in table[0]:
        values = [round(100 * t[name]) / 100 for t in table]
        print(f"  {name:28} {min(values):7.2f} {statistics.median(values):7.2f} {max(values):7.2f}")
    print("  over 5% without the next word:", sum(t["share without next word"] > 5 for t in table))
    print("  over 5% without both:", sum(t["share without both"] > 5 for t in table))


def left(sets):
    """Wrong verdicts that no condition stops."""
    for name, rows in load(sets):
        for given, judged in sorted(groups(rows).items()):
            for row in judged:
                if kind(row).startswith("wrong") and not any(tests(row).values()):
                    print(name, given, kind(row), row["name"], row["file"], row["box"], row["colour"], f"{row['failing_pct']:.1f}")


if __name__ == "__main__":
    asked = {f.__name__: f for f in (conditions, changes, heights, neighbour, gradient, first_words, left)}
    asked[sys.argv[1]](sys.argv[2:] or [s for s in SETS if s not in ("audit", "corpus")])
