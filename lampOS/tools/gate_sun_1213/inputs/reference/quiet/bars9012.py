#!/usr/bin/env python3
"""#9012's two bars on Sunday night's window card (#9697 goal 2, the PM's
c7648286688; designed in c7648425907): per build,
- bar 1: two-person talk left alone, at least 90%: room lines of other
  voices after an answered call (kind O) that nothing answered;
- bar 2: one person's follow-ups answered, at least 95%: the caller's own
  follow-up to the lamp (kind F) answered.
Kind S (the caller's voice talking to someone else) is counted and shown,
never barred.

Word-free: it reads only times, codes and cosines.

    python3 -I bars9012.py TRIALS.tsv LINES.tsv

TRIALS.tsv (header, tab-separated; times as seconds or ISO 8601 stamps):
    build  trial  kind  call_start  said_end  room_start  room_end
- build: P or G; kind: O, S or F.
- said_end: the end of the lamp's answer to the call, or - when the call
  got none: the trial is void and not read.
- room_start, room_end: the played room talk (O, S) or the follow-up (F).

All times in one run are one form; a mix is refused. Trial kinds and line
outcomes must use the exact codes listed below; unknown codes are refused
before any counts or verdicts are printed.

LINES.tsv (header): `build  t  outcome  printed  cosine`, every line the
coordinator cut on the card, answered or not.
- outcome: `answered` (answered verdict and speech), `held`, or `orphan` (spoke with no verdict,
  c7646063347), from the turn journal and the ORPHAN rows.
- printed: y or n (no print: under 1.5 s or begun over the lamp's voice);
  cosine: the gate's caller cosine, or - .

Bar 1 counts room lines: a line belongs to the trial whose room span
[room_start, room_end + 2 s) holds its start. Bar 2 counts follow-ups, one
per F trial: answered when a line in its span has both an answered verdict
and speech; orphan speech earns no F credit. With no such line it is not answered, a follow-up never cut as a line included (Reviewer 3's P2 on
#10370). Its unprinted row is the trials whose lines all had no print. In O and S a trial's later answer before the next call
counts against it too: one answered line is enough to say not left alone
for that line, and the chain's lines are room lines as well.
The point estimate decides, as #9012 states; the 95% Wilson interval and n
are shown beside it.
"""

import datetime
import math
import sys

TAIL_S = 2.0
BAR_ALONE = 0.90
BAR_ANSWERED = 0.95
SPOKE = {"answered", "orphan"}


def secs(value):
    try:
        return float(value)
    except ValueError:
        return datetime.datetime.fromisoformat(value).timestamp()


def one_form(values):
    """Whether every time is the same form: all numbers, or all stamps."""
    forms = set()
    for value in values:
        if value == "-":
            continue
        try:
            float(value)
            forms.add("seconds")
        except ValueError:
            forms.add("stamp")
    return len(forms) <= 1


def read_tsv(path):
    with open(path) as f:
        head = f.readline().rstrip("\n").split("\t")
        return [dict(zip(head, ln.rstrip("\n").split("\t"))) for ln in f if ln.strip()]


def wilson(k, n, z=1.96):
    if n == 0:
        return (math.nan, math.nan)
    p = k / n
    d = 1 + z * z / n
    c = (p + z * z / (2 * n)) / d
    h = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / d
    return (max(0.0, c - h), min(1.0, c + h))


def lines_of(trial, lines, next_call):
    """The lines of a trial: those begun in its room span, and, for O and S,
    any answered after it before the next call (the chain)."""
    start, end = secs(trial["room_start"]), secs(trial["room_end"]) + TAIL_S
    own = [ln for ln in lines if start <= secs(ln["t"]) < end]
    if trial["kind"] in ("O", "S"):
        own += [
            ln
            for ln in lines
            if end <= secs(ln["t"]) < next_call and ln["outcome"] in SPOKE
        ]
    return own


def tally(trials, lines):
    """Per build and kind: (good, total, unprinted good, unprinted total).
    For O and S, per room line, good being left alone; for F, per trial,
    good being answered."""
    out = {}
    for build in sorted({t["build"] for t in trials}):
        mine = [ln for ln in lines if ln["build"] == build]
        ts = sorted((t for t in trials if t["build"] == build), key=lambda t: secs(t["call_start"]))
        for i, trial in enumerate(ts):
            if trial["said_end"] == "-":
                continue
            next_call = secs(ts[i + 1]["call_start"]) if i + 1 < len(ts) else math.inf
            kind = trial["kind"]
            row = out.setdefault((build, kind), [0, 0, 0, 0])
            own = lines_of(trial, mine, next_call)
            if kind == "F":
                answered = any(ln["outcome"] == "answered" for ln in own)
                row[0] += answered
                row[1] += 1
                if own and all(ln["printed"] != "y" for ln in own):
                    row[2] += answered
                    row[3] += 1
                continue
            for ln in own:
                good = ln["outcome"] not in SPOKE
                row[0] += good
                row[1] += 1
                if ln["printed"] != "y":
                    row[2] += good
                    row[3] += 1
    return out


def main(argv):
    if len(argv) != 2:
        sys.stderr.write(__doc__)
        return 2
    trials, lines = read_tsv(argv[0]), read_tsv(argv[1])
    if any(t.get("kind") not in {"O", "S", "F"} for t in trials):
        sys.stderr.write("unknown trial kind; expected O, S or F; refused\n")
        return 2
    if any(ln.get("outcome") not in {"answered", "held", "orphan"} for ln in lines):
        sys.stderr.write("unknown line outcome; expected answered, held or orphan; refused\n")
        return 2
    times = [t[k] for t in trials for k in ("call_start", "said_end", "room_start", "room_end")]
    if not one_form(times + [ln["t"] for ln in lines]):
        sys.stderr.write("times mix seconds and ISO stamps: two clocks; refused\n")
        return 2
    out = tally(trials, lines)
    names = {"O": ("bar1_left_alone", BAR_ALONE), "F": ("bar2_answered", BAR_ANSWERED), "S": ("s_left_alone", None)}
    for (build, kind), (good, n, ugood, un) in sorted(out.items()):
        name, bar = names[kind]
        lo, hi = wilson(good, n)
        share = good / n if n else math.nan
        verdict = "" if bar is None else ("\tPASS" if share >= bar else "\tFAIL")
        print(
            f"{build}\t{name}\t{good}/{n}\t{share:.1%}\t[{lo:.1%}, {hi:.1%}]"
            f"\tunprinted {ugood}/{un}{verdict}"
        )
    for build in sorted({b for b, _ in out}):
        o, f = out.get((build, "O")), out.get((build, "F"))
        if o and f and o[1] and f[1]:
            both = o[0] / o[1] >= BAR_ALONE and f[0] / f[1] >= BAR_ANSWERED
            print(f"{build}\tBOTH\t{'PASS' if both else 'FAIL'}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
