#!/usr/bin/env python3
"""The causes table for #9697 goal 2 (plan v2, "How to measure", offline):
each talk arm's lines, request by request, with why each was let out, held
or declined, and the chains the answers made. Like P2-FW-CAUSES, for the
nights the going-on decline (`LAMP_GOING_ON_MAY_DECLINE`) is on.

Word-free by construction: it reads the bus through item2_counts.read_bus,
which refuses voice/heard and voice/said, and prints only counts, request
numbers, paths, scores, seconds and codes.

    python3 -I causes.py [--declined FILE] ROOT ARM [ARM ...]

The saved verdicts.txt keeps only the words rule's and lamp-name's lines, not
the worker's `request N: declined by the model` (Tests + Etc, 10 Dec), so
the declines come from FILE: one `TIME REQUEST` a line, TIME the journal's
short-iso-precise stamp, as the PM's read-only hand step writes it. A
request counts for an arm only when its TIME falls in that arm's span (its
first line's start to 60 s after its last line's end, on Unix time through
the voice clock's base), so a restart's reused numbers cannot cross arms.
Without FILE, verdicts.txt is searched as before.

ROOT holds <arm>/bus/<topic>.jsonl and <arm>/verdicts.txt (live-run-wed's
layout). For each arm:

- CAUSE rows, one a line in the order lines began: its turn verdict, whether
  the journal says the model declined it (`request N: declined by the
  model`), its reason as item2_counts rebuilds the one rule (called,
  going_on, after_call, heard_call, other), the words rule's path and score
  for it, and its start after the end of the lamp's last words (gap_s, 0 when
  begun over them).
- CHAIN rows: each answer that is not a going-on line opens a chain, and the
  going-on answers after it join it until the next opener.
- A SUM row: answered by reason, declined by reason, and the going-on lines'
  decline rate (declined over declined plus answered).

The reasons are rebuilt by time and by the rule's journal, not read from the
worker, so a line the rule held for another reason shows as its time says;
the verdict column says what happened.
"""

import re
import sys
from datetime import datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import item2_counts as ic  # noqa: E402

DECLINED = re.compile(r"request (\d+): declined by the model")


SPAN_AFTER_US = 60_000_000
STAMP_OFFSET = re.compile(r"([+-]\d{2})(\d{2})$")


def unix_us(stamp):
    """Microseconds since the epoch of a short-iso-precise stamp
    (2026-12-10T23:52:00.123456+0700); the offset gets its colon for
    Pythons before 3.11."""
    return int(datetime.fromisoformat(STAMP_OFFSET.sub(r"\1:\2", stamp)).timestamp() * 1e6)


def read_declined_file(path):
    """(unix µs, request) pairs of the hand step's file."""
    out = []
    with open(path, errors="replace") as f:
        for raw in f:
            parts = raw.split()
            if len(parts) == 2 and parts[1].isdigit():
                out.append((unix_us(parts[0]), int(parts[1])))
    return out


def read_declined(arm_dir, lines=None, file_rows=None):
    """Requests the model declined in this arm."""
    if file_rows is None:
        path = arm_dir / "verdicts.txt"
        if not path.exists():
            return set()
        with path.open(errors="replace") as f:
            return {int(m.group(1)) for m in map(DECLINED.search, f) if m}
    base = ic.CLOCKS.get(arm_dir.name, (None,))[0]
    starts = [ln["began"] for ln in lines.values() if ln["began"] is not None]
    if base is None or not starts:
        return set()
    ends = [ln["ended"] or ln["began"] for ln in lines.values() if ln["began"] is not None]
    lo, hi = min(starts) + base, max(ends) + base + SPAN_AFTER_US
    return {req for at, req in file_rows if lo <= at <= hi and req in lines}


def reasons_for_all(lines, hearings, rule, bound):
    """Every line with a start, by the same tests as item2_counts.classify;
    only an answered call moves the call's 15 s on."""
    order = sorted((r for r, ln in lines.items() if ln["began"] is not None),
                   key=lambda r: lines[r]["began"])
    spans = [(ln["began"], ln["ended"] or ln["began"]) for ln in lines.values()
             if ln["began"] is not None]
    out, called_at = {}, None
    for req in order:
        ln = lines[req]
        b = ln["began"]
        answered = ln["verdict"] == "answered"
        called, path, score = rule.get(req, (False, None, None))
        end = ic.words_end_before(bound, b)
        gap = None if end is None else max(0, b - end)
        if called:
            why = ("called", path, score)
            if answered:
                called_at = ln["ended"] or b
        elif gap is not None and gap <= ic.WITHIN_US:
            why = ("going_on", path, score)
        elif called_at is not None and 0 <= b - called_at <= ic.CALL_CARRIES_FOR_US:
            why = ("after_call", path, score)
        else:
            free = [sc for at, sc in hearings
                    if 0 <= b - at <= ic.CALL_CARRIES_FOR_US
                    and not any(s <= at <= e for s, e in spans)]
            if free:
                why = ("heard_call", "no_line", max(free))
                if answered:
                    called_at = ln["ended"] or b
            else:
                why = ("other", path, score)
        out[req] = (why, gap)
    return order, out


def chains(order, lines, reasons):
    """(opener request, opener reason, going-on answers after it)."""
    found = []
    for req in order:
        if lines[req]["verdict"] != "answered":
            continue
        kind = reasons[req][0][0]
        if kind == "going_on" and found:
            found[-1][2].append(req)
        else:
            found.append((req, kind, []))
    return found


def main(argv):
    if len(argv) < 3:
        raise SystemExit(__doc__)
    file_rows = None
    if argv[1] == "--declined":
        file_rows = read_declined_file(argv[2])
        argv = argv[:1] + argv[3:]
        if len(argv) < 3:
            raise SystemExit(__doc__)
    root = Path(argv[1])
    for arm in argv[2:]:
        arm_dir = ic.arm_dir_of(root, arm)
        lines, hearings, words = ic.build_lines(arm_dir)
        bound = ic.bind_words(lines, words)
        rule = ic.read_rule(arm_dir)
        declined = read_declined(arm_dir, lines, file_rows)
        order, reasons = reasons_for_all(lines, hearings, rule, bound)
        start = lines[order[0]]["began"] if order else 0
        source = "file" if file_rows is not None else "verdicts"
        print(f"ARM {arm} lines={len(order)} declined={len(declined)} declined_from={source}")
        for req in order:
            (kind, path, score), gap = reasons[req]
            ln = lines[req]
            sc = f"{score:.3f}" if score is not None else "-"
            gp = f"{gap / 1e6:.1f}" if gap is not None else "-"
            print(f"  CAUSE {arm} request={req} t_s={(ln['began'] - start) / 1e6:.1f} "
                  f"verdict={ln['verdict'] or '-'} declined={'yes' if req in declined else 'no'} "
                  f"reason={kind} path={path or '-'} score={sc} gap_s={gp}")
        for opener, kind, after in chains(order, lines, reasons):
            print(f"  CHAIN {arm} opener={opener} reason={kind} replies={1 + len(after)} "
                  f"going_on={','.join(map(str, after)) or '-'}")
        answered, declined_by = {}, {}
        for req in order:
            kind = reasons[req][0][0]
            if lines[req]["verdict"] == "answered":
                answered[kind] = answered.get(kind, 0) + 1
            if req in declined:
                declined_by[kind] = declined_by.get(kind, 0) + 1
        go_a, go_d = answered.get("going_on", 0), declined_by.get("going_on", 0)
        rate = f"{go_d}/{go_a + go_d}" if go_a + go_d else "-"
        fmt = lambda d: " ".join(f"{k}={v}" for k, v in sorted(d.items())) or "-"  # noqa: E731
        print(f"  SUM {arm} answered: {fmt(answered)} | declined: {fmt(declined_by)} "
              f"| going_on_declined={rate}")


if __name__ == "__main__":
    main(sys.argv)
