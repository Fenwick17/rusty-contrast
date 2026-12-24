"""Judge the rules of "A typed gradient compared with the next word" in docs/DETECTOR-EVAL.md.

Usage: python3 first-word.py <run with the code of main> <run with the change>
Run from the repository root. Reads two runs of `cargo eval-detect --two-lines <run> <set ...>`
on the opened sets. Rule 6 is judged by `--gradient-typed`. Nothing here is a choice.
"""

import json
import sys
from collections import Counter
from pathlib import Path

OUTPUT = Path("target/detector-eval")
TYPED = ("gradient-dev", "gradient-held-out", "steep-dev", "gradient-large-held-out")
OTHERS = (
    "corpus neighbour-dev neighbour-held-out shadow-dev shadow-held-out single-held-out sky-dev"
    " sky-held-out steep-final steep-held-out text-variety"
).split()
WHOLE_LINE = ("neat", "tight", "loose")
results = []


def say(rule, text, holds):
    results.append(holds)
    print(f"{'holds ' if holds else 'MISSED'} {rule}: {text}")


def pairs(name):
    before, after = (
        json.loads((OUTPUT / "two-lines" / run / f"{name}.json").read_text()) for run in sys.argv[1:3]
    )
    assert len(before) == len(after)
    for old, new in zip(before, after):
        assert all(old[k] == new[k] for k in ("name", "file", "box", "given"))
    return list(zip(before, after))


def lost(both, status):
    """Right verdicts of one kind with the code of main, and how many are no longer given."""
    right = [p for p in both if p[0]["status"] == status and p[0]["truth_fails"] == (status == "fail")]
    return sum(new["status"] != status for _, new in right), len(right)


def main():
    sets = {name: pairs(name) for name in (*TYPED, *OTHERS)}
    gradient = {n: [p for p in sets[n] if p[0]["given"] == "gradient"] for n in TYPED}
    every = [p for n in TYPED for p in gradient[n]]
    assert all(gradient.values())

    the_42 = [
        p for p in gradient["gradient-large-held-out"]
        if "-vanish-" in p[0]["name"] and p[0]["box"] == "word"
        and p[0]["status"] == "fail" and not p[0]["truth_fails"]
    ]
    now = Counter(new["status"] + " " + (new["reason"] or "") for _, new in the_42)
    say("1", f"{len(the_42)} wrong FAILs on main, now {dict(now)}",
        len(the_42) == 42 and all(new["status"] != "fail" for _, new in the_42))

    wrong = [new for _, new in every if new["status"] == "pass" and new["truth_fails"]]
    before = sum(old["status"] == "pass" and old["truth_fails"] for old, _ in every)
    say("2", f"{len(wrong)} wrong PASSes in {len(every)} checks, {before} on main", not wrong)
    for row in wrong[:5]:
        print("        ", row["name"], row["file"], row["box"])

    for status, limit in (("pass", 1), ("fail", 3)):
        gone, whole = lost(every, status)
        say("3", f"right {status.upper()} lost {gone} of {whole} ({100 * gone / whole:.2f}%), at most {limit}%",
            100 * gone <= limit * whole)
        print("         by set", {n: "{} of {}".format(*lost(gradient[n], status)) for n in TYPED})

    for judged, name in ((True, "readable and low"), (False, "traps")):
        whole = [p for p in every if p[0]["box"] in WHOLE_LINE and (p[0]["group"] != "trap") == judged]
        moved = sum(old["numbers"] != new["numbers"] for old, new in whole)
        text = f"{name}, whole line in the box: numbers differ in {moved} of {len(whole)}"
        if judged:
            say("4", text, not moved)
        else:
            print("report 4,", text)

    single = [p for both in sets.values() for p in both if p[0]["given"] != "gradient"]
    say("5", f"{sum(old != new for old, new in single)} of {len(single)} single-colour checks differ",
        all(old == new for old, new in single))

    moves = Counter(
        (old["status"], new["status"], "true FAIL" if old["truth_fails"] else "true PASS")
        for old, new in every if old["status"] != new["status"]
    )
    print("changed verdicts:", dict(moves) or "none")
    print("ALL HOLD" if all(results) else "A RULE IS MISSED")


if __name__ == "__main__":
    main()
