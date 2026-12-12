#!/usr/bin/env python3
"""The search by sound's first counts (#9697, the rule set in c7652602301,
for #10390's shadow `LAMP_SECOND_STT_SEARCH`).

From lamp-voice's journal, per request (codes and numbers only; no word is
in any of these lines):
- the words rule's line, `name words: call|no call path=P score=S line=C
  line_words=W …` (not `path=late`, not shadow);
- the shadow at the line's end, `request N heard: words W, under 0.65: K;
  search 1: best C at S s` or `; search 1: no hit`. A line with no
  `search 1:` was not searched (Flux, or not English): `unsearched`.

`S` is the hit's start in the line's own stream, which begins at the line's
start with a short lead. The lead is measured, not assumed: on the calls
the rule called, `S - best_step_ms / 1000` per call with a hit; its median
is the lead, and a spread (max - min) over 0.5 s stops the window test.

Calls (`--calls`, tab-separated with a header: `clip`, `request` (the
call's own line), `question` (its question's request, or empty) and
`best_step_ms` (the call's best name step from its line's start, or empty)):
- a hit is in the call's own window when `S - lead` is in [-0.3, +2.5] s;
- a refused call (`no call`) is taken at bar b when its hit is in the
  window with `C >= b`;
- rows by words class for refused calls at 0.9 or more, refused calls under
  0.9 apart, and two controls: the called calls (a hit in the window), the
  question lines (any hit).

Talk (`--talk`, tab-separated with a header: `request`, `outside` (1 when
the line began 20 s or more after the end of the lamp's last speaking),
`near_lamp` (1 when within 2.5 s of the lamp's words)): an open at bar b is
a `no call` line with `C >= b` begun outside the window.

Usage:
  search_count.py --calls CALLS.tsv JOURNAL...
  search_count.py --talk LINES.tsv JOURNAL...
"""
import argparse
import csv
import re
import statistics
import sys
from collections import defaultdict

RULED = re.compile(
    r"request (?P<request>\d+): name words: (?P<call>call|no call) path=(?P<path>[a-z_]+) "
    r"score=(?P<score>[0-9.]+) line=(?P<line>[a-z_]+) line_words=(?P<words>\d+) "
)
HEARD = re.compile(r"request (?P<request>\d+) heard: words \d+, under 0\.65: \d+(?P<rest>.*)")
HIT = re.compile(r"; search 1: best (?P<c>[0-9.]+) at (?P<s>[0-9.]+) s")
NO_HIT = re.compile(r"; search 1: no hit")
BARS = (0.5, 0.7, 0.9)
WINDOW = (-0.3, 2.5)
SPREAD_MOST = 0.5
HEARD_FROM = 0.9


def journal_of(lines):
    """The rule's line and the search's best hit per request: a hit is
    `(C, S)`, `None` for no hit; a request with no shadow line, or one with
    no `search 1:`, is absent from the hits (`unsearched`)."""
    rules, hits = {}, {}
    for text in lines:
        if " shadow " in text:
            continue
        found = HEARD.search(text)
        if found:
            request, rest = int(found["request"]), found["rest"]
            hit = HIT.search(rest)
            if hit:
                hits.setdefault(request, (float(hit["c"]), float(hit["s"])))
            elif NO_HIT.search(rest):
                hits.setdefault(request, None)
            continue
        found = RULED.search(text)
        if found and found["path"] != "late":
            rules.setdefault(int(found["request"]), found)
    return rules, hits


def lead_of(rows, rules, hits):
    """The stream's lead from the called calls with a hit: its median and
    spread, or None with no such call."""
    leads = []
    for row in rows:
        request = int(row["request"])
        ruled, hit = rules.get(request), hits.get(request)
        if ruled is None or ruled["call"] != "call" or not hit or not row.get("best_step_ms"):
            continue
        leads.append(hit[1] - int(row["best_step_ms"]) / 1000)
    if not leads:
        return None
    return statistics.median(leads), max(leads) - min(leads), len(leads)


def in_window(hit, lead):
    return hit is not None and WINDOW[0] <= hit[1] - lead <= WINDOW[1]


def calls_table(rows, rules, hits, lead):
    """Rows of `(label, n, taken at each bar, out of window, no hit,
    unsearched)`; a control row's `taken` is a hit in the window (called
    calls) or any hit (question lines)."""
    groups = defaultdict(list)
    for row in rows:
        request = int(row["request"])
        ruled = rules.get(request)
        if ruled is None:
            continue
        if ruled["call"] == "call":
            groups["control: called calls"].append((request, "window"))
        elif float(ruled["score"]) >= HEARD_FROM:
            groups[f"refused >= 0.9: {ruled['line']}"].append((request, "window"))
        else:
            groups["refused < 0.9"].append((request, "window"))
        if row.get("question"):
            groups["control: question lines"].append((int(row["question"]), "any"))
    table = []
    for label in sorted(groups):
        members = groups[label]
        taken = []
        for bar in BARS:
            count = 0
            for request, how in members:
                hit = hits.get(request)
                if hit is None or hit[0] < bar:
                    continue
                if how == "any" or in_window(hit, lead):
                    count += 1
            taken.append(count)
        outside = sum(
            1 for request, how in members
            if how == "window" and hits.get(request) is not None and not in_window(hits[request], lead)
        )
        no_hit = sum(1 for request, _ in members if request in hits and hits[request] is None)
        unsearched = sum(1 for request, _ in members if request not in hits)
        table.append((label, len(members), *taken, outside, no_hit, unsearched))
    return table


def talk_table(rows, rules, hits):
    """Per bar: opens (a `no call` line with `C >= b`, begun outside the
    window), and of them how many began near the lamp's words."""
    out = []
    for bar in BARS:
        opens = near = 0
        for row in rows:
            request = int(row["request"])
            ruled, hit = rules.get(request), hits.get(request)
            if ruled is None or ruled["call"] != "no call" or not hit or hit[0] < bar:
                continue
            if row["outside"] != "1":
                continue
            opens += 1
            near += row.get("near_lamp") == "1"
        out.append((bar, opens, near))
    return out


def read_rows(path):
    with open(path, newline="") as file:
        return list(csv.DictReader(file, delimiter="\t"))


def main(argv):
    parser = argparse.ArgumentParser()
    which = parser.add_mutually_exclusive_group(required=True)
    which.add_argument("--calls")
    which.add_argument("--talk")
    parser.add_argument("journals", nargs="+")
    args = parser.parse_args(argv)
    lines = []
    for name in args.journals:
        with open(name, errors="replace") as file:
            lines.extend(file)
    rules, hits = journal_of(lines)
    out = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    if args.talk:
        out.writerow(("bar", "opens", "of_them_near_lamp"))
        out.writerows(talk_table(read_rows(args.talk), rules, hits))
        return 0
    rows = read_rows(args.calls)
    lead = lead_of(rows, rules, hits)
    if lead is None:
        print("no called call with a hit: the lead can't be measured, no window test", file=sys.stderr)
        return 2
    median, spread, n = lead
    print(f"lead: median {median:.2f} s, spread {spread:.2f} s, n {n}", file=sys.stderr)
    if spread > SPREAD_MOST:
        print(f"STOP: the lead's spread is over {SPREAD_MOST} s; S doesn't place a hit", file=sys.stderr)
        return 3
    out.writerow(("row", "n", *(f"taken_{bar}" for bar in BARS), "out_of_window", "no_hit", "unsearched"))
    out.writerows(calls_table(rows, rules, hits, median))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
