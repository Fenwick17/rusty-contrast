"""Judge the rules of "Two lines in one box" in docs/DETECTOR-EVAL.md.

Usage: python3 two-lines.py <opened|held-out>
Run from the repository root. Reads two runs of `cargo eval-detect --two-lines <run> <set ...>`,
`main` and `branch`, and the count of docs/SURE-VERDICT-COUNT.md. Nothing here is a choice.
"""

import importlib.util
import json
import sys
from collections import Counter
from pathlib import Path

spec = importlib.util.spec_from_file_location(
    "count", Path(__file__).with_name("sure-verdict-count.py")
)
count = importlib.util.module_from_spec(spec)
spec.loader.exec_module(count)

RUNS = Path("target/detector-eval/two-lines")
ONE_LINE = (
    "gradient-dev gradient-held-out gradient-large-held-out patch-dev patch-held-out shadow-dev "
    "shadow-held-out sky-dev sky-held-out steep-dev steep-final steep-held-out text-variety"
).split()
COLOURS = ("typed", "estimated")
VERDICTS = ("pass", "fail")
FIRED = "OtherTextInArea"
results = []


def pairs(name):
    """Every check with the code of `main` and with the change."""
    before, after = (json.loads((RUNS / run / f"{name}.json").read_text()) for run in ("main", "branch"))
    assert len(before) == len(after)
    for old, new in zip(before, after):
        assert key(old) == key(new)
    return list(zip(before, after))


def key(row):
    return row["name"], row["file"], row["box"], row["given"]


def is_right(row):
    return row["status"] in VERDICTS and row["truth_fails"] == (row["status"] == "fail")


def lost(judged):
    return sum(new["status"] not in VERDICTS for _, new in judged)


def rule(name, value, whole, percent):
    """At most `percent` of `whole`, in whole numbers. A share of nothing never holds."""
    holds = whole > 0 and 100 * value <= percent * whole
    say(name, f"{value} of {whole} ({100 * value / max(1, whole):.2f}%, at most {percent}%)", holds)


def say(name, text, holds):
    results.append(holds)
    print(f"{'holds ' if holds else 'MISSED'} {name}: {text}")


def safety(name, both):
    """Rule 6: only a PASS or a FAIL that becomes CAN'T CONFIRM for the new reason."""
    bad = Counter()
    for old, new in both:
        bad["numbers"] += old["numbers"] != new["numbers"]
        if (old["status"], old["reason"]) != (new["status"], new["reason"]):
            wanted = old["status"] in VERDICTS and new["status"] == "unverified" and new["reason"] == FIRED
            bad["other change"] += not wanted
    say(f"6, {name}", f"{len(both)} checks, {dict(+bad) or 'nothing else changed'}", not +bad)


def close_lines(name, percents):
    both = pairs(name)
    table = {key(r): r for r in json.loads((count.FOLDER / f"{name}.json").read_text())}
    most_left, most_lost = percents
    for given in COLOURS:
        own = [(old, new) for old, new in both if old["given"] == given]
        for old, _ in own:
            assert old["status"] == table[key(old)]["status"], key(old)
        wrong = [
            (old, new)
            for old, new in own
            if old["status"] == "fail" and not old["truth_fails"]
        ]
        sure = [p for p in wrong if not any(count.tests(table[key(p[0])]).values())]
        stay = sum(new["status"] == "fail" for _, new in sure)
        text = f"{stay} of {len(sure)} sure wrong FAILs stay"
        if name == "neighbour-dev":
            say(f"1, {given}", text, len(sure) == 28 and stay == 0)
        else:
            print(f"       1, {given}: {text}")
        left = [
            p
            for p in wrong
            if p[0]["group"] == "strong by faint" and "cut letters" not in count.risks(table[key(p[0])])
        ]
        still = [new for _, new in left if new["status"] == "fail"]
        rule(f"2, {given}", len(still), len(left), most_left)
        for part in ("box", "font", "size", "file"):
            print(f"         stay by {part}:", dict(Counter(r[part] for r in still)))
        for verdict in VERDICTS:
            alone = [p for p in own if p[0]["group"].endswith("alone") and is_right(p[0]) and p[0]["status"] == verdict]
            rule(f"3, {given} {verdict}", lost(alone), len(alone), most_lost)
            fonts = Counter(old["font"] for old, new in alone if new["status"] not in VERDICTS)
            if fonts:
                print("         lost by font:", dict(fonts))
            beside = [p for p in own if not p[0]["group"].endswith("alone") and is_right(p[0]) and p[0]["status"] == verdict]
            print(f"         with a second line: {lost(beside)} of {len(beside)} right {verdict} lost")
    safety(name, both)
    fired = [new for _, new in both if new["reason"] == FIRED]
    print(f"       fired {len(fired)}, with an empty band {sum(bool(r['empty_band']) for r in fired)}")


def one_line():
    for name in ONE_LINE:
        both = pairs(name)
        for given in COLOURS:
            right = [
                p
                for p in both
                if p[0]["given"] == given
                and is_right(p[0])
                and not (name.startswith("shadow") and p[0]["group"] != "plain")
            ]
            rule(f"4, {name}, {given}", lost(right), len(right), 1)
            apart = {v: f"{lost(j)} of {len(j)}" for v in VERDICTS if (j := [p for p in right if p[0]["status"] == v])}
            if lost(right):
                print("         ", apart, dict(Counter(old["font"] for old, new in right if new["status"] not in VERDICTS)))
        safety(name, both)


def corpus():
    both = pairs("corpus")
    for given in COLOURS:
        fired = [new for _, new in both if new["given"] == given and new["reason"] == FIRED]
        own = [new for _, new in both if new["given"] == given]
        labelled = [r["name"] for r in fired if r["box"] == "labelled"]
        say(f"5, {given}, labelled", f"{len(labelled)} of {sum(r['box'] == 'labelled' for r in own)} {labelled}", not labelled)
        sizes = [r["name"] for r in fired if r["box"] != "labelled"]
        rule(f"5, {given}, sizes", len(sizes), sum(r["box"] != "labelled" for r in own), 2)
        if sizes:
            print("         ", dict(Counter(sizes)))
    safety("corpus", both)


if sys.argv[1] == "opened":
    close_lines("neighbour-dev", (10, 1))
    one_line()
    corpus()
else:
    close_lines("neighbour-held-out", (10, 2))
print("every rule holds" if all(results) else f"{results.count(False)} rules missed")
