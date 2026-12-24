"""Judge the rules of "Letters hidden behind bars" in docs/DETECTOR-EVAL.md.

Usage: python3 hidden-found.py <opened|held-out|truth|adopt>
Run from the repository root. Reads two runs of `cargo eval-detect --two-lines <run> <set ...>`:
`round-2`, which has the core of `main`, and `hidden-found`. `truth` counts the drawn boxes of
`bars-held-out` and reads no result. `adopt` judges the runs `adopt-main` and `adopt` by "adoption
check" in the same file, with the corpus of `round-2`. Nothing here is a choice.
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


OUTPUT = Path("target/detector-eval")
RUNS = OUTPUT / "two-lines"
PATCHES = ("patch-dev", "patch-held-out")
SHADOWS = ("shadow-dev", "shadow-held-out")
GRADIENTS = (
    "gradient-dev gradient-held-out gradient-large-held-out steep-dev steep-final steep-held-out"
).split()
SETS = (
    *GRADIENTS, *PATCHES, *SHADOWS, "sky-dev", "sky-held-out", "text-variety",
    "neighbour-dev", "neighbour-held-out", "single-held-out",
)
COLOURS = ("typed", "estimated")
FIRED = "LettersMayBeHidden"
BOXES_OF_14 = {
    "128": ("neat", "tight", "loose", "shifted", "word"),
    "96": ("neat", "tight", "loose", "shifted", "word"),
    "72": ("neat", "tight", "loose", "shifted"),
}
THE_3 = (
    ("script-36-4a0d16-soft-1round", "jpg", "grown", "typed"),
    ("script-36-fff3c4-sharp-2block", "jpg", "grown", "typed"),
    ("script-36-fff3c4-sharp-2block", "jpg", "grown", "estimated"),
)
results = []


def key(row):
    return row["name"], row["file"], row["box"], row["given"]


def pairs(name, runs=("round-2", "hidden-found")):
    """Every check with the code of `main` and with the change."""
    before, after = (json.loads((RUNS / run / f"{name}.json").read_text()) for run in runs)
    assert len(before) == len(after)
    for old, new in zip(before, after):
        assert key(old) == key(new)
    return list(zip(before, after))


def drawn(name):
    return {(c["name"], c["box"]): c for c in json.loads((OUTPUT / name / "cases.json").read_text())}


def say(name, text, holds):
    results.append(holds)
    print(f"{'holds ' if holds else 'MISSED'} {name}: {text}")


def share(value, whole):
    return f"{value} of {whole} ({100 * value / max(1, whole):.2f}%)"


def rule(name, value, whole, percent):
    """At most `percent` of `whole`, in whole numbers. A share of nothing never holds."""
    say(name, f"{share(value, whole)}, at most {percent}%", whole > 0 and 100 * value <= percent * whole)


def passes(both):
    return sum(old["status"] == "pass" for old, _ in both), sum(new["status"] == "pass" for _, new in both)


def safety(name, both):
    """Rule 6: only a PASS that becomes CAN'T CONFIRM for the new reason."""
    bad = Counter()
    for old, new in both:
        bad["numbers"] += old["numbers"] != new["numbers"]
        if (old["status"], old["reason"]) != (new["status"], new["reason"]):
            wanted = old["status"] == "pass" and (new["status"], new["reason"]) == ("unverified", FIRED)
            bad["other change"] += not wanted
    say(f"6, {name}", f"{len(both)} checks, {dict(+bad) or 'nothing else changed'}", not +bad)


def right_pass_lost(name, both, counted):
    """Rule 4: per set, and per font in the set."""
    for given in COLOURS:
        own = [p for p in both if p[0]["given"] == given and p[0]["status"] == "pass" and not p[0]["truth_fails"]]
        judged = [p for p in own if counted(p[0])]
        lost = [old for old, new in judged if new["status"] != "pass"]
        rule(f"4, {name}, {given}", len(lost), len(judged), 2)
        whole, gone = (Counter(row["font"] for row in rows) for rows in ([p[0] for p in judged], lost))
        for font in sorted(whole):
            if gone[font]:
                rule(f"4, {name}, {given}, font {font}", gone[font], whole[font], 5)
        if lost:
            print("         lost by", *(dict(Counter(row[part] for row in lost)) for part in ("size", "box", "file")))
        rest = [p for p in own if not counted(p[0])]
        if rest:
            print("         left out, lost:", share(sum(new["status"] != "pass" for _, new in rest), len(rest)))


def the_14(both):
    names = {
        (f"trap-script-{size}-solid-photo-patch", "jpg", box) for size, boxes in BOXES_OF_14.items() for box in boxes
    }
    for given in COLOURS:
        own = [p for p in both if p[0]["given"] == given and key(p[0])[:3] in names]
        assert len(own) == 14 and all(old["status"] == "pass" for old, _ in own)
        still = [key(new)[:3] for _, new in own if new["status"] == "pass"]
        say(f"1, {given}", f"{len(still)} of 14 pass {still or ''}", not still)


def hidden(name, both, is_hidden):
    """Rule 3 on the opened sets: wrong PASSes before and after, by the text that was measured."""
    count = {key(r): r.get("route") for r in json.loads((OUTPUT / "sure-count" / f"{name}.json").read_text())}
    for given in COLOURS:
        own = [p for p in both if p[0]["given"] == given and p[0]["truth_fails"] and is_hidden(p[0])]
        before, after = passes(own)
        found = [p for p in own if p[0]["status"] == "pass" and count[key(p[0])] != "OneColour"]
        print(
            f"report 3, {name}, {given}: {before} of {len(own)} pass on main, {after} now;"
            f" where the finder found the text {len(found)}, now {passes(found)[1]}"
        )


def opened():
    for name in SETS:
        both = pairs(name)
        cases = drawn(name) if name in GRADIENTS + list(SHADOWS) else {}
        case = lambda row: cases[row["name"], row["box"]]
        if name == "gradient-large-held-out":
            the_14(both)
        if name == "patch-held-out":
            found = {key(new): new["status"] for _, new in both if key(new) in THE_3}
            print("report 2:", sum(status == "pass" for status in found.values()), "of", len(found), "pass", found)
        counted = lambda row: True
        if name in GRADIENTS:
            hidden(name, both, lambda row: case(row)["trap"])
            counted = lambda row: not case(row)["trap"]
        elif name in PATCHES:
            hidden(name, both, lambda row: row["hidden"])
        elif name in SHADOWS:
            headline = headlines(name)
            both = [p for p in both if p[0]["group"] == "plain"]
            counted = lambda row: (row["name"], row["box"]) not in headline
        right_pass_lost(name, both, counted)
        safety(name, pairs(name))
    corpus()


def headlines(name):
    """The boxes of a shadow set with a part of a headline, as `two-lines.py` works them out."""
    source = Path(__file__).with_name("two-lines.py").read_text()
    parts = {"__file__": __file__, "__name__": "two_lines"}
    # Without its last lines, which judge that section's own rules.
    exec(source[: source.index('\nif sys.argv[1] == "opened":')], parts)
    return parts["with_a_headline"](name)


def corpus():
    both = pairs("corpus")
    fired = [new for old, new in both if new["reason"] == FIRED and old["reason"] != FIRED]
    for given in COLOURS:
        own = [r["name"] for r in fired if r["given"] == given and r["box"] == "labelled"]
        say(f"5, {given}, labelled", f"{len(own)} of 42 {own or ''}", not own)
        sizes = [r["name"] for r in fired if r["given"] == given and r["box"] != "labelled"]
        rule(f"5, {given}, sizes", len(sizes), 378, 2)
        if sizes:
            print("         ", dict(Counter(sizes)))
    assert Counter(old["box"] == "labelled" for old, _ in both) == {True: 84, False: 756}
    safety("corpus", both)


def kind_of(case):
    """What a box of `bars-held-out` is for rule 3 and 4, from its drawing alone."""
    if not case["bars"]:
        return "no bars"
    if case["truth"]["box"]["failing_pct"] <= 5:
        return "bars, 5% or less fails"
    return "hidden area, far thicker" if case["far_thicker"] else "hidden area, thin bars"


def held_out():
    both, cases = pairs("bars-held-out"), drawn("bars-held-out")
    case = lambda row: cases[row["name"], row["box"]]
    for given in COLOURS:
        own = [p for p in both if p[0]["given"] == given and kind_of(case(p[0])).startswith("hidden area")]
        thick = [p for p in own if case(p[0])["far_thicker"]]
        judged = [p for p in thick if given == "estimated" or not case(p[0])["near"]]
        before, after = passes(judged)
        rule(f"3, {given}", after, len(judged), 2)
        print("         on main:", share(before, len(judged)))
        print("         now:", dict(Counter(new["status"] for _, new in judged)))
        still = [new for _, new in judged if new["status"] == "pass"]
        for part in ("font", "size", "bars", "width", "levels", "soft"):
            if still:
                print(f"         pass by {part}:", dict(Counter(case(row)[part] for row in still)))
        apart = {
            "thin bars": [p for p in own if not case(p[0])["far_thicker"]],
            "near bars, far thicker": [p for p in thick if case(p[0])["near"]],
            "every hidden area": own,
            "bars, 5% or less fails": [
                p for p in both if p[0]["given"] == given and kind_of(case(p[0])) == "bars, 5% or less fails"
            ],
        }
        for name, rows in apart.items():
            print(f"         {name}: on main {share(passes(rows)[0], len(rows))}, now {share(passes(rows)[1], len(rows))}")
    right_pass_lost("bars-held-out", [p for p in both if not case(p[0])["bars"]], lambda row: True)
    safety("bars-held-out", both)


def truth():
    cases = drawn("bars-held-out").values()
    for name in sorted({kind_of(c) for c in cases}):
        own = [c for c in cases if kind_of(c) == name]
        by = [dict(Counter(c[part] for c in own)) for part in ("box", "font")]
        print(f"{name}: {len(own)} boxes, {sum(c['near'] for c in own)} near;", *by)
    print("usual stroke:", {f"{c['font']} {c['size']}": c["usual_stroke"] for c in cases})


def verdict(row):
    return row["status"], row["reason"], row["numbers"]


def adopt():
    """The adoption check: rules A and B on `bars-held-out`, C on the corpus."""
    both, cases = pairs("bars-held-out", ("adopt-main", "adopt")), drawn("bars-held-out")
    kind = lambda row: kind_of(cases[row["name"], row["box"]])
    assert len(both) == 2 * 2 * len(cases)
    for given in COLOURS:
        own = [p for p in both if p[0]["given"] == given]
        right = [p for p in own if p[0]["status"] == "pass" and not p[0]["truth_fails"]]
        rule(f"A, {given}", sum(new["status"] != "pass" for _, new in right), len(right), 0.5)
        for part in ("no bars", "bars, 5% or less fails"):
            rows = [p for p in right if kind(p[0]) == part]
            print(f"         {part}, lost:", share(sum(new["status"] != "pass" for _, new in rows), len(rows)))
        changed = [(old, new) for old, new in own if verdict(old) != verdict(new)]
        wanted = [
            (old, new)
            for old, new in changed
            if old["status"] == "pass"
            and old["truth_fails"]
            and verdict(new) == ("unverified", FIRED, old["numbers"])
        ]
        other = [p for p in changed if p not in wanted]
        say(f"B, {given}", f"{len(changed)} changed, {len(other)} not a wrong PASS stopped", not other)
        moves = Counter((kind(old), old["file"], old["status"], new["status"], new["reason"]) for old, new in other)
        for move, count in moves.most_common(12):
            print("        ", count, *move)
        wrong = [p for p in own if p[0]["status"] == "pass" and p[0]["truth_fails"]]
        print(f"report {given}: wrong PASSes stopped {share(len(wanted), len(wrong))}")
        for part in ("hidden area, far thicker", "hidden area, thin bars"):
            rows = [p for p in own if kind(p[0]) == part]
            print(f"         {part}: {passes(rows)} of {len(rows)} pass, on main and now")
    both = pairs("corpus", ("round-2", "adopt"))
    for given in COLOURS:
        for name, whole in (("labelled", 42), ("sizes", 378)):
            own = [p for p in both if p[0]["given"] == given and (p[0]["box"] == "labelled") == (name == "labelled")]
            assert len(own) == whole
            changed = sum(verdict(old) != verdict(new) for old, new in own)
            say(f"C, {given}, {name}", f"{changed} of {whole} changed", not changed)


if sys.argv[1] == "truth":
    truth()
elif sys.argv[1] == "adopt":
    adopt()
else:
    opened() if sys.argv[1] == "opened" else held_out()
    print("every rule holds" if all(results) else f"{results.count(False)} rules missed")
