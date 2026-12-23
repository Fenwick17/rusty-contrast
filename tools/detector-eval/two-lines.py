"""Judge the rules of "Two lines in one box, round 2" in docs/DETECTOR-EVAL.md.

Usage: python3 two-lines.py <opened|held-out>
Run from the repository root. Reads two runs of `cargo eval-detect --two-lines <run> <set ...>`,
`main` and `round-2`, and the count of docs/SURE-VERDICT-COUNT.md. Nothing here is a choice.
Round 1 was judged by this file as it was in commit fb1fff6.
"""

import importlib.util
import json
import sys
from collections import Counter
from pathlib import Path



def script(name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(f"{name}.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


count = script("sure-verdict-count")

RUNS = Path("target/detector-eval/two-lines")
ONE_LINE = (
    "gradient-dev gradient-held-out gradient-large-held-out patch-dev patch-held-out shadow-dev "
    "shadow-held-out sky-dev sky-held-out steep-dev steep-final steep-held-out text-variety"
).split()
COLOURS = ("typed", "estimated")
VERDICTS = ("pass", "fail")
FIRED = "OtherTextInArea"
# "Equally wrong alone": the failing shares differ by at most this many points.
SAME_SHARE = 0.2
results = []


def pairs(name):
    """Every check with the code of `main` and with the change."""
    before, after = (json.loads((RUNS / run / f"{name}.json").read_text()) for run in ("main", "round-2"))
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


def equally_wrong_alone(row, by_key):
    """Whether the same line without its neighbour fails wrongly by the same share."""
    name = row["name"].replace("strong_by_faint", "strong_alone")
    alone = by_key[name, row["file"], row["box"], row["given"]]
    assert alone["group"] == "strong alone" and not alone["truth_fails"]
    return alone["status"] == "fail" and abs(alone["failing_pct"] - row["failing_pct"]) <= SAME_SHARE


def with_a_headline(name):
    """The boxes of a shadow set that contain a pixel of a headline, by picture and box."""
    shadow = script("shadow-cases")
    chosen = shadow.SETS[name.removeprefix("shadow-")]
    covers, found = {}, set()
    for case in json.loads((RUNS.parent / name / "cases.json").read_text()):
        font, size = case["font"], case["size"]
        spacing = case["name"].removeprefix(f"{font}-{size}-").split("-")[0]
        place = font, size, spacing
        if place not in covers:
            cap, space = shadow.CAPS[size], round(shadow.SPACINGS[spacing] * shadow.CAPS[size])
            line = shadow.cover(chosen["words"], chosen["fonts"][font], cap, 220).getbbox()
            draw = lambda words, top: shadow.cover(words, shadow.HEADLINE_FONT, cap, top)
            _, first, _, last = draw(chosen["headlines"][0], 0).getbbox()
            above = draw(chosen["headlines"][0], line[1] - space - (last - first))
            below = draw(chosen["headlines"][1], line[3] + space)
            covers[place] = line, shadow.np.maximum(above, below) > 0
        line, headlines = covers[place]
        x, y, width, height = case["area"]
        if case["box"] == "neat":
            # The line is where it was when the set was drawn.
            assert (x, y, x + width, y + height) == (line[0] - 4, line[1] - 4, line[2] + 4, line[3] + 4)
        if headlines[y : y + height, x : x + width].any():
            found.add((case["name"], case["box"]))
    return found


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
        say(f"1, {given}", text, stay == 0 and (name != "neighbour-dev" or len(sure) == 28))
        left = [
            p
            for p in wrong
            if p[0]["group"] == "strong by faint" and "cut letters" not in count.risks(table[key(p[0])])
        ]
        by_key = {key(old): old for old, _ in own}
        apart = [p for p in left if equally_wrong_alone(p[0], by_key)]
        counted = [p for p in left if p not in apart]
        still = [new for _, new in counted if new["status"] == "fail"]
        rule(f"2, {given}", len(still), len(counted), most_left)
        stay_apart = sum(new["status"] == "fail" for _, new in apart)
        print(f"         equally wrong alone: {len(apart)}, of which {stay_apart} stay")
        print(f"         counted as in round 1: {len(still) + stay_apart} of {len(left)}")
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
    print("       fired", sum(new["reason"] == FIRED for _, new in both))


def one_line(names):
    for name in names:
        both = pairs(name)
        shadows = name.startswith("shadow")
        headline = with_a_headline(name) if shadows else set()
        for given in COLOURS:
            right = [
                p
                for p in both
                if p[0]["given"] == given
                and is_right(p[0])
                and not (shadows and p[0]["group"] != "plain")
            ]
            alone = [p for p in right if (p[0]["name"], p[0]["box"]) not in headline]
            one_line_rule(f"4, {name}, {given}", alone)
            if name == "single-held-out":
                one_line_rule(f"4, {name}, {given}, plain", [p for p in alone if p[0]["group"] == "plain"])
            if shadows:
                print(f"         counted as in round 1: {lost(right)} of {len(right)}")
        safety(name, both)


def one_line_rule(name, right):
    rule(name, lost(right), len(right), 1)
    if lost(right):
        apart = {v: f"{lost(j)} of {len(j)}" for v in VERDICTS if (j := [p for p in right if p[0]["status"] == v])}
        gone = [old for old, new in right if new["status"] not in VERDICTS]
        print("         ", apart, *(dict(Counter(r[part] for r in gone)) for part in ("font", "box", "group")))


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
    one_line(ONE_LINE)
    corpus()
else:
    close_lines("neighbour-held-out", (10, 2))
    one_line(["single-held-out"])
print("every rule holds" if all(results) else f"{results.count(False)} rules missed")
