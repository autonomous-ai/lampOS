#!/usr/bin/env python3
"""Replay a talk arm's answers under item 1 (the going-on decline, with and
without the carry) and item 3 (separator (b) at a cell), for #9697 goal 2
(the PM, 10 Dec 23:57: Wednesday's desk-call chain, p2).

Word-free by construction: it reads the bus through item2_counts.read_bus,
which refuses voice/heard and voice/said, and prints only counts, request
numbers, probabilities and rates.

    python3 -I replay_chain.py ROOT HOURS ARM

HOURS is the arm's registered hours (p2: 0.9745). The model's decline can't
be replayed offline, so it is a rate: D_STAGE1 is stage 1's room-talk decline
on the night profile (30 of 119, c7574454202), with 0 and 1 as the bounds.

The answered lines are walked in the order they began, with their reasons as
item2_counts rebuilds the one rule:

- a call item 3 closes at (N, S) is held: no words of its own;
- a going-on line is let out only if it still begins within 20 s of the end
  of the lamp's last words still played (a declined or held line's answer is
  gone, and renews nothing);
- a going-on line let out is declinable when it answers in its own place,
  and, with the carry (#10027), also when its words are answered under a
  held line that cut it before its words; it is then declined with
  probability D, and answered otherwise;
- every other answer stands as it was.

Each branch is followed exactly, so the result is the expected count of
replies, and its distribution, not a sample.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import item2_counts as ic  # noqa: E402
import item3_counts as i3  # noqa: E402

D_STAGE1 = 30 / 119
DS = (0.0, D_STAGE1, 1.0)
CELL = (10, 0.7)  # item 3's pick (c7582786803)


def carried(lines, req):
    """Whether `req`'s words were answered under a held line that cut it
    before any of them played: a line not answered, begun after `req`
    ended and before `req`'s first word."""
    ln = lines[req]
    first = ln.get("first_word")
    if ln["ended"] is None or first is None:
        return False
    return any(o["verdict"] != "answered" and o["began"] is not None
               and ln["ended"] <= o["began"] < first
               for r, o in lines.items() if r != req)


def closed_by_item3(arm_dir, n, s):
    """The calls item 3 closes at (n, s), as `item3_counts read` gives
    them."""
    spans, base = i3.line_spans(arm_dir)
    calls = i3.line_calls(arm_dir)
    if base is None:
        return set()
    steps = ic.on_voice_clock(arm_dir, "name_step", base)
    heard = ic.on_voice_clock(arm_dir, "name_heard", base)
    at = i3.heard_ats(spans, calls, steps, heard)
    closed, _, _, _ = i3.judge(spans, calls, at, n, s)
    return set(closed)


def replay(order, lines, reasons, bound, d, carry, closed):
    """{replies: probability} over every branch."""
    by_owner = {}
    for s, e, owner in bound:
        by_owner.setdefault(owner, []).append((s, e))
    own = by_owner.get(None, [])
    out = {}

    def words_end(before, kept):
        end = None
        for owner in kept:
            for s, e in by_owner.get(owner, []):
                if s <= before and (end is None or e > end):
                    end = e
        for s, e in own:
            if s <= before and (end is None or e > end):
                end = e
        return end

    def walk(i, kept, replies, p):
        if p == 0:
            return
        if i == len(order):
            out[replies] = out.get(replies, 0) + p
            return
        req = order[i]
        kind = reasons[req][0]
        b = lines[req]["began"]
        if kind in ("called", "heard_call") and req in closed:
            walk(i + 1, kept, replies, p)
            return
        if kind == "going_on":
            end = words_end(b, kept)
            if end is None or max(0, b - end) > ic.WITHIN_US:
                walk(i + 1, kept, replies, p)  # held: no window left
                return
            if not carried(lines, req) or carry:
                walk(i + 1, kept, replies, p * d)  # declined
                walk(i + 1, kept | {req}, replies + 1, p * (1 - d))
                return
        walk(i + 1, kept | {req}, replies + 1, p)

    walk(0, frozenset(), 0, 1.0)
    return out


def main(argv):
    if len(argv) != 4:
        raise SystemExit(__doc__)
    root, hours, arm = Path(argv[1]), float(argv[2]), argv[3]
    arm_dir = ic.arm_dir_of(root, arm)
    lines, hearings, words = ic.build_lines(arm_dir)
    bound = ic.bind_words(lines, words)
    for s, _, owner in bound:
        if owner is not None:
            ln = lines[owner]
            if ln.get("first_word") is None or s < ln["first_word"]:
                ln["first_word"] = s
    rule = ic.read_rule(arm_dir)
    order, reasons = ic.classify(lines, hearings, rule, bound)
    closed = closed_by_item3(arm_dir, *CELL)
    print(f"ARM {arm} hours={hours} answered={len(order)} "
          f"carried={','.join(str(r) for r in order if carried(lines, r)) or '-'} "
          f"item3_closes={','.join(map(str, sorted(closed))) or '-'}")
    for name, use_closed in (("item1", set()), ("item1+item3", closed), ("item3", closed)):
        for carry in (False, True):
            for d in DS if name != "item3" else (0.0,):
                if name == "item3" and carry:
                    continue
                dist = replay(order, lines, reasons, bound, d, carry, use_closed)
                mean = sum(k * p for k, p in dist.items())
                spread = " ".join(f"{k}:{p:.3f}" for k, p in sorted(dist.items()))
                label = name if name == "item3" else f"{name} carry={'on' if carry else 'off'} d={d:.3f}"
                print(f"  REPLAY {arm} {label} expected_replies={mean:.2f} "
                      f"an_hour={mean / hours:.2f} p_at_most_1_reply={sum(p for k, p in dist.items() if k <= 1):.3f} "
                      f"replies={spread}")


if __name__ == "__main__":
    main(sys.argv)
