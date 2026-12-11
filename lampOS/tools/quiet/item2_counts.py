#!/usr/bin/env python3
"""Item 2's counts for #9697 goal 2 (registration c7582275266): which answers
the "no renewal after a weak call" rule would hold, replayed from kept bus files.

Word-free by construction: it never opens voice/heard or voice/said, and
prints only counts, request numbers, paths, scores and codes.

    python3 -I item2_counts.py ROOT ARM [ARM ...]

ROOT holds <arm>/bus/<topic>.jsonl and <arm>/verdicts.txt (live-run-wed's
layout). For each arm it rebuilds every answered line's let-out reason as the
second route's one rule has it (`worker::simple_verdict`, `follows_on::due`):

- called: the words rule's line for the request says `call` on an acting path;
- going_on: begun within 20 s of the end of the lamp's last words, every
  answer's words moving that end on;
- after_call: begun within 15 s of a call let out (`CALL_CARRIES_FOR`);
- heard_call: begun within 15 s of a hearing of the name in no line;
- other: none of these (printed, never guessed).

Then, for each X in XS, it replays the answered lines with item 2's rule: after
a weak call (words-rule path not `sure`, score under X; a heard call by its
hearing's score), the answer to a going-on line moves the window on only if
the name was heard inside that line. A going-on line that is then begun past
the window is held; its answer, and so its words, are gone for the lines
after it. Nothing else changes.
"""

import base64
import json
import re
import sys
from pathlib import Path

WITHIN_US = 20_000_000  # follows_on::WITHIN_US
CALL_CARRIES_FOR_US = 15_000_000  # worker::CALL_CARRIES_FOR
XS = (0.70, 0.90, 0.999)  # registered, all three reported
# What Wednesday's posted results say each talk arm answered, and why
# (c7564191815, c7567764896, c7578915744). The rebuild must give these again
# before any of its counts are read.
EXPECT = {
    "p2": {544: "called", 547: "going_on", 548: "going_on", 550: "going_on"},
    "m2": {},
    "a1b": {},
}
ACTING_PATHS = {"sure", "line", "line_vowel", "segment", "segment_greeting",
                "segment_short", "segment_near", "line_another", "late"}

CLOCKS = {}  # arm -> (voice base, spread, name base, spread), µs

RULE_LINE = re.compile(
    r"request (\d+): name words: (call|no call) path=(\S+)( shadow)?(?: score=([0-9.]+))?")


def read_bus(arm_dir, topic):
    """(header, payload) pairs of one topic file; line 1 is the file header."""
    path = arm_dir / "bus" / f"{topic}.jsonl"
    if topic in ("voice_heard", "voice_said"):
        raise SystemExit("refused: this tool never reads words")
    if not path.exists():
        return []
    out = []
    with path.open() as f:
        for n, raw in enumerate(f):
            if n == 0 or not raw.strip():
                continue
            rec = json.loads(raw)
            payload = json.loads(base64.b64decode(rec["payload_b64"]))
            out.append((rec["header"], payload))
    return out


def read_rule(arm_dir):
    """request -> (called, path, score), the acting call if any, else the last."""
    rule = {}
    path = arm_dir / "verdicts.txt"
    if not path.exists():
        return rule
    with path.open(errors="replace") as f:
        raws = f.readlines()
    for raw in raws:
        m = RULE_LINE.search(raw)
        if not m:
            continue
        req, verdict, p, shadow, score = m.groups()
        req = int(req)
        called = verdict == "call" and not shadow and p in ACTING_PATHS
        entry = (called, p, float(score) if score else None)
        if req in rule and rule[req][0] and not called:
            continue
        rule[req] = entry
    return rule


def clock_base(rows):
    """at_unix_ms*1000 - at_us of a topic's headers: (median, spread), both
    in µs, or (None, None) with no rows."""
    bases = sorted(h["at_unix_ms"] * 1000 - h["at_us"] for h, _ in rows)
    if not bases:
        return None, None
    return bases[len(bases) // 2], bases[-1] - bases[0]


def on_voice_clock(arm_dir, topic, voice_base):
    """(at, score) of name_heard or name_step, at the sound's start, moved
    from lamp-name's clock onto the voice's through Unix time: the two
    processes' at_us have different bases (Tests + Etc, 10 Dec: 21,603.9 s
    apart on Wednesday's arms)."""
    out = []
    for h, p in read_bus(arm_dir, topic):
        unix_us = h["at_unix_ms"] * 1000
        out.append((unix_us - voice_base - 1000 * p["ago_ms"], p["score"]))
    return sorted(out)


def build_lines(arm_dir):
    """request -> dict(began, ended, verdict, cut); the hearings and the
    lamp's words, all on the voice's clock."""
    lines = {}
    timing_rows = read_bus(arm_dir, "voice_timing")
    for _, p in timing_rows:
        req = p["request"]
        at = p["stamp"]["at_us"]
        ln = lines.setdefault(req, {"began": None, "ended": None, "cut": None})
        if p["state"] == "listening" and p["event"] == "state":
            if ln["began"] is None or at < ln["began"]:
                ln["began"] = at
        elif p["state"] in ("thinking", "speaking") and ln["began"] is not None:
            if ln["ended"] is None or at < ln["ended"]:
                ln["ended"] = at
        if p["event"] in ("interrupted", "cancelled"):
            if ln["cut"] is None or at < ln["cut"]:
                ln["cut"] = at
    verdicts = {}
    for _, p in read_bus(arm_dir, "voice_turn"):
        verdicts[p["request"]] = p["verdict"]
    playouts = {}
    for _, p in read_bus(arm_dir, "voice_playout"):
        playouts.setdefault(p["request"], []).append((p["start_us"], p["end_us"]))
    words = []
    for req, ivs in playouts.items():
        cut = lines.get(req, {}).get("cut")
        for s, e in ivs:
            if cut is not None:
                if s >= cut:
                    continue
                e = min(e, cut)
            words.append((s, e))
    for req, ln in lines.items():
        ln["verdict"] = verdicts.get(req)
    voice_base, voice_spread = clock_base(timing_rows)
    name_base, name_spread = clock_base(read_bus(arm_dir, "name_heard"))
    CLOCKS[arm_dir.name] = (voice_base, voice_spread, name_base, name_spread)
    hearings = on_voice_clock(arm_dir, "name_heard", voice_base) if voice_base is not None else []
    return lines, hearings, sorted(words)


def bind_words(lines, words):
    """Each piece of the lamp's words with the answered line it follows: the
    latest answered line that ended before the piece began, or None (the
    lamp's own words). The lamp's words play under a later request number
    than the line they answer (Wednesday's p2: 544's answer as 545, 548's as
    549, Tests + Etc 10 Dec), so the request on the playout is not used."""
    ends = sorted((ln["ended"], r) for r, ln in lines.items()
                  if ln["verdict"] == "answered" and ln["ended"] is not None)
    bound = []
    for s, e in words:
        owner = None
        for ended, r in ends:
            if ended <= s:
                owner = r
            else:
                break
        bound.append((s, e, owner))
    return bound


def words_end_before(bound, began, owners=None):
    """End of the lamp's last words begun playing by `began`; with `owners`,
    only words of those answers (and the lamp's own, owner None)."""
    end = None
    for s, e, owner in bound:
        if s > began:
            continue
        if owners is not None and owner is not None and owner not in owners:
            continue
        if end is None or e > end:
            end = e
    return end


def name_in(hearings, began, ended):
    return [sc for at, sc in hearings if began <= at <= (ended or began)]


def classify(lines, hearings, rule, bound):
    """Each answered line's reason, as the one rule lets it out today."""
    order = sorted((r for r, ln in lines.items()
                    if ln["verdict"] == "answered" and ln["began"] is not None),
                   key=lambda r: lines[r]["began"])
    spans = [(ln["began"], ln["ended"] or ln["began"]) for ln in lines.values()
             if ln["began"] is not None]
    reasons, called_at = {}, None
    for req in order:
        ln = lines[req]
        b = ln["began"]
        called, path, score = rule.get(req, (False, None, None))
        end = words_end_before(bound, b)
        if called:
            why = ("called", path, score)
            called_at = ln["ended"] or b
        elif end is not None and max(0, b - end) <= WITHIN_US:
            why = ("going_on", None, None)
        elif called_at is not None and 0 <= b - called_at <= CALL_CARRIES_FOR_US:
            why = ("after_call", None, None)
        else:
            free = [sc for at, sc in hearings
                    if 0 <= b - at <= CALL_CARRIES_FOR_US
                    and not any(s <= at <= e for s, e in spans)]
            if free:
                why = ("heard_call", "no_line", max(free))
                called_at = ln["ended"] or b
            else:
                why = ("other", path, score)
        reasons[req] = why
    return order, reasons


def replay(lines, hearings, order, reasons, x, bound):
    """Item 2 at bar x: the going-on answers it holds."""
    kept, held, weak = [], [], False
    renewing = set()  # answers whose words move the window on
    for req in order:
        kind, path, score = reasons[req]
        ln = lines[req]
        if kind in ("called", "heard_call"):
            weak = path != "sure" and score is not None and score < x
            kept.append(req)
            renewing.add(req)
            continue
        if kind == "going_on":
            end = words_end_before(bound, ln["began"], renewing)
            if end is None or max(0, ln["began"] - end) > WITHIN_US:
                held.append(req)
                continue
            kept.append(req)
            if not weak or name_in(hearings, ln["began"], ln["ended"]):
                renewing.add(req)
            continue
        kept.append(req)
        renewing.add(req)
    return kept, held


def arm_dir_of(root, arm):
    """The arm's folder, refusing when its bus is missing: an arm name that
    doesn't match the night's segments must stop the count, never read as 0."""
    arm_dir = root / arm
    if not (arm_dir / "bus").is_dir():
        raise SystemExit(f"refused: no bus for arm {arm!r} under {root}")
    return arm_dir


def main(argv):
    if len(argv) < 3:
        raise SystemExit(__doc__)
    root = Path(argv[1])
    for arm in argv[2:]:
        arm_dir = arm_dir_of(root, arm)
        lines, hearings, words = build_lines(arm_dir)
        bound = bind_words(lines, words)
        rule = read_rule(arm_dir)
        order, reasons = classify(lines, hearings, rule, bound)
        no_start = sum(1 for ln in lines.values()
                       if ln["verdict"] == "answered" and ln["began"] is None)
        print(f"ARM {arm} answered={len(order)} answered_no_start={no_start} "
              f"hearings={len(hearings)} rule_lines={len(rule)}")
        vb, vs, nb, ns = CLOCKS[arm]
        fmt = lambda v: "-" if v is None else f"{v / 1e6:.3f}"  # noqa: E731
        print(f"  CLOCK {arm} voice_base_s={fmt(vb)} voice_spread_s={fmt(vs)} "
              f"name_base_s={fmt(nb)} name_spread_s={fmt(ns)}")
        for req in order:
            kind, path, score = reasons[req]
            sc = f"{score:.3f}" if score is not None else "-"
            print(f"  LINE {arm} request={req} reason={kind} path={path or '-'} score={sc}")
        counts = {}
        for kind, _, _ in reasons.values():
            counts[kind] = counts.get(kind, 0) + 1
        print(f"  REASONS {arm} " + " ".join(f"{k}={v}" for k, v in sorted(counts.items())))
        if arm in EXPECT:
            got = {r: reasons[r][0] for r in order}
            ok = got == EXPECT[arm]
            print(f"  CHECK {arm} {'OK' if ok else 'MISMATCH: its counts are not to be read'}")
        calls = [r for r in order if reasons[r][0] in ("called", "heard_call")]
        for x in XS:
            kept, held = replay(lines, hearings, order, reasons, x, bound)
            weak_calls = [r for r in calls
                          if reasons[r][1] != "sure" and reasons[r][2] is not None
                          and reasons[r][2] < x]
            by_path = {}
            for r in weak_calls:
                by_path[reasons[r][1]] = by_path.get(reasons[r][1], 0) + 1
            print(f"  X={x} {arm} answered_after={len(kept)} held={len(held)} "
                  f"held_requests={','.join(map(str, held)) or '-'} "
                  f"weak_calls={len(weak_calls)}/{len(calls)} weak_by_path="
                  + (",".join(f"{k}:{v}" for k, v in sorted(by_path.items())) or "-"))


if __name__ == "__main__":
    main(sys.argv)
