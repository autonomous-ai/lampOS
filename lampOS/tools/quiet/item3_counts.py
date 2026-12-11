#!/usr/bin/env python3
"""Item 3's counts for #9697 goal 2 (registration c7582275266): separator (b),
a line-path call while talk is going on, replayed from kept bus files.

Word-free by construction: it never opens voice/heard or voice/said, and
prints only counts, request numbers, paths, scores and codes.

    python3 -I item3_counts.py tune ROOT ARM [ARM ...]
    python3 -I item3_counts.py read N S ROOT ARM [ARM ...]

`tune` prints every cell of the registered grid (N in NS, S in SS): only for
the tune side. `read` prints one cell, the chosen one, for everything else,
so the read side is never seen across the grid.

The predicate: a hearing the words rule made a call on the `line` path, with
a score under S, is not a call when another line the voice took ended within
N s before the hearing's start. `decide` then goes on to its later paths:
under (4a)'s bars (segment 0.1, greeting and short off, near 0.9) the
segment's second read still makes it a call when it opens as the call
(`greeting_lamp`, `greeting_lam_or_lamb`). A segment read of another class at
0.9 or over may still be near (`near` is not in the journal): counted apart
as `unknown`, never as closed.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from item2_counts import RULE_LINE, arm_dir_of, clock_base, on_voice_clock, read_bus  # noqa: E402

NS = (2, 5, 10)  # seconds
SS = (0.70, 0.90, 0.999)
SEGMENT_BAR = 0.1  # (4a)
NEAR_BAR = 0.9  # (4a)
CALL_CLASSES = {"greeting_lamp", "greeting_lam_or_lamb"}
S_US = 1_000_000
SEGMENT_BEFORE_US = 1_400_000  # name_rule::SEGMENT_BEFORE_US
STEP_RUN_GAP_US = 250_000  # steps come about every 80 ms while the score is up


def line_spans(arm_dir):
    """request -> (first, last) `listening` stamp: the line as the voice
    heard it, whatever became of it; and the voice clock's base."""
    spans = {}
    rows = read_bus(arm_dir, "voice_timing")
    for _, p in rows:
        if p["state"] != "listening" or p["event"] != "state":
            continue
        at = p["stamp"]["at_us"]
        b, e = spans.get(p["request"], (at, at))
        spans[p["request"]] = (min(b, at), max(e, at))
    return spans, clock_base(rows)[0]


def hearing_start(began, ruled_at, steps, heard):
    """Where the ruled hearing began, on the voice clock, and from what.
    `after_ms` is when the rule was said, not where the name began (Tests +
    Etc, 10 Dec). The rule reads the line's highest step so far, so: the
    highest of lamp-name's steps from the segment's start to the ruling's
    time (the earliest of equals), walked back through its run of steps to
    where the score first rose; else a hearing of the name in that window;
    else the line's start (the strict side: the shortest gap)."""
    lo = began - SEGMENT_BEFORE_US
    window = [(at, sc) for at, sc in steps if lo <= at <= ruled_at]
    if window:
        top = max(range(len(window)), key=lambda i: (window[i][1], -i))
        start = window[top][0]
        for at, _ in reversed(window[:top]):
            if start - at > STEP_RUN_GAP_US:
                break
            start = at
        return start, "step"
    near = [at for at, _ in heard if lo <= at <= ruled_at]
    if near:
        return near[-1], "heard"
    return began, "line_start"


def line_calls(arm_dir):
    """The words rule's acting calls on the `line` path: request -> (score,
    segment class, after_ms)."""
    calls = {}
    path = arm_dir / "verdicts.txt"
    if not path.exists():
        return calls
    with path.open(errors="replace") as f:
        raws = f.readlines()
    for raw in raws:
        m = RULE_LINE.search(raw)
        if not m:
            continue
        req, verdict, p, shadow, score = m.groups()
        if verdict != "call" or shadow or p != "line" or score is None:
            continue
        seg = _field(raw, "segment")
        after = _field(raw, "after_ms")
        calls[int(req)] = (float(score), seg, int(after) if after and after.isdigit() else 0)
    return calls


def _field(raw, name):
    key = f" {name}="
    i = raw.find(key)
    if i < 0:
        return None
    return raw[i + len(key):].split()[0]


def gap_before(spans, req, heard_at):
    """Seconds from the end of the latest other line ended by `heard_at`,
    or None."""
    ends = [e for r, (b, e) in spans.items() if r != req and e <= heard_at]
    if not ends:
        return None
    return (heard_at - max(ends)) / S_US


LINE_BEFORE_US = 300_000  # name_rule::LINE_BEFORE_US


def before_best(spans, steps, req, heard_at):
    """lamp-name's best step in the latest other line ended by `heard_at`,
    from 0.3 s before its start to its end: a high one may be a call missed,
    and `req` its repeat (Hear, #9697). None when there's no such line or
    step."""
    ended = [(e, b) for r, (b, e) in spans.items() if r != req and e <= heard_at]
    if not ended:
        return None
    e, b = max(ended)
    scores = [sc for at, sc in steps if b - LINE_BEFORE_US <= at <= e]
    return max(scores) if scores else None


def heard_ats(spans, calls, steps, heard):
    """request -> (hearing start, source) for each line-path call."""
    out = {}
    for req, (_, _, after_ms) in calls.items():
        if req in spans:
            b = spans[req][0]
            out[req] = hearing_start(b, b + 1000 * after_ms, steps, heard)
    return out


def judge(spans, calls, heard_at, n, s):
    """(closed, rescued, unknown, kept) request lists at cell (n, s)."""
    closed, rescued, unknown, kept = [], [], [], []
    for req in sorted(calls):
        score, seg, after_ms = calls[req]
        if req not in heard_at or score >= s:
            kept.append(req)
            continue
        gap = gap_before(spans, req, heard_at[req][0])
        if gap is None or gap > n:
            kept.append(req)
        elif score >= SEGMENT_BAR and seg in CALL_CLASSES:
            rescued.append(req)
        elif score >= NEAR_BAR and seg not in (None, "none", "ok_lamp"):
            unknown.append(req)
        else:
            closed.append(req)
    return closed, rescued, unknown, kept


def show(arm, n, s, result):
    closed, rescued, unknown, kept = result
    j = lambda xs: ",".join(map(str, xs)) or "-"  # noqa: E731
    print(f"  CELL {arm} N={n} S={s} closed={len(closed)} rescued={len(rescued)} "
          f"unknown={len(unknown)} kept={len(kept)} closed_requests={j(closed)} "
          f"unknown_requests={j(unknown)}")


def main(argv):
    if len(argv) < 4 or argv[1] not in ("tune", "read"):
        raise SystemExit(__doc__)
    if argv[1] == "tune":
        cells = [(n, s) for n in NS for s in SS]
        root, arms = Path(argv[2]), argv[3:]
    else:
        n, s = int(argv[2]), float(argv[3])
        if n not in NS or s not in SS:
            raise SystemExit("refused: not a registered cell")
        cells = [(n, s)]
        root, arms = Path(argv[4]), argv[5:]
    for arm in arms:
        arm_dir = arm_dir_of(root, arm)
        spans, voice_base = line_spans(arm_dir)
        calls = line_calls(arm_dir)
        steps = on_voice_clock(arm_dir, "name_step", voice_base) if voice_base is not None else []
        heard = on_voice_clock(arm_dir, "name_heard", voice_base) if voice_base is not None else []
        at = heard_ats(spans, calls, steps, heard)
        sources = {}
        for _, src in at.values():
            sources[src] = sources.get(src, 0) + 1
        print(f"ARM {arm} mode={argv[1]} lines={len(spans)} line_path_calls={len(calls)} "
              f"steps={len(steps)} hearing_from=" + (",".join(
                  f"{k}:{v}" for k, v in sorted(sources.items())) or "-"))
        for n, s in cells:
            result = judge(spans, calls, at, n, s)
            show(arm, n, s, result)
            if argv[1] == "read":
                # Each closed call, with the line before's best step: a
                # closed repeat of a missed call is a goal-1 cost (Hear).
                for req in result[0]:
                    best = before_best(spans, steps, req, at[req][0])
                    gap = gap_before(spans, req, at[req][0])
                    print(f"    CLOSED {arm} request={req} score={calls[req][0]:.3f} "
                          f"gap_s={gap:.1f} before_best="
                          + ("none" if best is None else f"{best:.3f}"))


if __name__ == "__main__":
    main(sys.argv)
