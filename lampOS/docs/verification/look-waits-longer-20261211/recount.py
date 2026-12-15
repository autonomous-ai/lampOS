"""LAMP_LOOK_WAITS_LONGER's figures, counted again (see README.md).

  python3 recount.py                         # from look-turns.tsv beside this file
  python3 recount.py RUN journal.txt         # one run's rows, from its lamp journal

A look turn is a request the journal says a picture went with. Its first token
is round 1's `first event in N ms`; a percentile is the sorted list's value at
index floor(q * n).
"""
import os
import re
import sys


def rows_from_journal(run, path):
    text = open(path, errors="replace").read()
    looks = sorted(set(map(int, re.findall(r"a picture of \d+ bytes went with request (\d+)", text))))
    first = {}
    for request, ms in re.findall(r"request (\d+) chat round 1 first event in (\d+) ms", text):
        first.setdefault(int(request), int(ms))
    ended = {int(r): int(ms) for r, ms in re.findall(r"request (\d+) look round had not begun in (\d+) ms", text)}
    cut = set(map(int, re.findall(r"request (\d+): the look's answer was cut before any of its words were sent", text)))
    for request in looks:
        if request in first:
            outcome = "began"
        elif request in ended:
            outcome = "not_begun_in_5s"
        elif request in cut:
            outcome = "cut_by_a_newer_line"
        else:
            outcome = "no_outcome_logged"
        yield [run, str(request), outcome, str(first.get(request, "-")), str(ended.get(request, "-"))]


def figures(rows):
    for run in sorted({row[0] for row in rows}, reverse=True):
        mine = [row for row in rows if row[0] == run]
        began = sorted(int(row[3]) for row in mine if row[2] == "began")
        count = lambda outcome: sum(row[2] == outcome for row in mine)
        at = lambda q: began[int(q * len(began))] / 1000
        print(
            f"{run}: {len(mine)} look turns; began {len(began)}, not begun in 5 s {count('not_begun_in_5s')}, "
            f"cut by a newer line {count('cut_by_a_newer_line')}, no outcome logged {count('no_outcome_logged')}; "
            f"first token on the {len(began)} begun: p50 {at(0.5):.2f} s, p90 {at(0.9):.2f} s, max {began[-1] / 1000:.2f} s"
        )


if len(sys.argv) == 3:
    for row in rows_from_journal(sys.argv[1], sys.argv[2]):
        print("\t".join(row))
else:
    here = os.path.join(os.path.dirname(os.path.abspath(__file__)), "look-turns.tsv")
    lines = [line.rstrip("\n").split("\t") for line in open(here)]
    figures([row for row in lines[1:] if row and row[0]])
