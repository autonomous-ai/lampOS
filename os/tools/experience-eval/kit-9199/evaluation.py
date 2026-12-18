"""Count/time-only request attribution for the local experience kit."""
import bisect
import datetime
import math
import re

VERSION = "experience-score/2"
TAIL_SECONDS = 5.0
# This covers rounding of saved offsets, not an unmeasured acoustic delay.
DEFAULT_UNCERTAINTY = 0.001
# The provider (Live) route prints the same verdict lines as `lamp-voice provider:`.
PREFIX = r"^lamp-voice(?: second| provider)?: "
GRAMMAR = {
    "heard": re.compile(PREFIX + r"request (\d+) heard (\d+) words(?:, the last (\d+) ms after the line ended)?$"),
    "answered": re.compile(PREFIX + r"request (\d+): its answer is played: (.+)$"),
    "held": re.compile(PREFIX + r"request (\d+): its answer is held back: (.+)$"),
    # A carried line let out over the one rule's hold writes no played/held line; this fixed line is its verdict
    # (second_provider.rs, `heeded = None`; journal_counts keeps it whole since #10671).
    "let_out": re.compile(PREFIX + r"request (\d+): (?:said by a called name held with the look|after a called name held "
                          r"with the look, within the call's carry): the call's line, let out \((?:PAI|LAMP)_NAME_ALONE_LOOKS\)$"),
    "first_audio": re.compile(PREFIX + r"request (\d+) first answer audio (\d+) ms(?: after the words were heard)?$"),
    "speaker": re.compile(PREFIX + r"request (\d+) piece (\d+) handed to the speaker: (\d+) ms of audio$"),
}
# #10173 (point 6): the body's first move for a call, as journal_counts keeps it, and how long after a call's end.
BODY_CALLED = re.compile(r"lamp-body: (?:step \d+ )?gesture called$")
CALL_MOVE_S = 1.0
# #10173: a held line's rule, kept by journal_counts.held_kept as written: "held (PAI_X)" (LAMP_X in older journals)
# or "held (#N)".
HELD_BY = re.compile(r"\(((?:PAI|LAMP)_[A-Z0-9_]+|#\d{1,6})\)\s*$")
STARTS = [
    re.compile(PREFIX + r"request (\d+): a line with no call yet: not said on voice/state \((?:PAI|LAMP)_SIMPLE_CALL, #\d+\)$"),
    re.compile(PREFIX + r"request (\d+): the line after the bare name, taken at once \((?:PAI|LAMP)_CALL_TAKES_NEXT_LINE\)$"),
    re.compile(PREFIX + r"request (\d+): memory scope (?:the room's|a known face's|held by a gap): .+$"),
    re.compile(PREFIX + r"request (\d+) goes on from request \d+(?:, the bare call it is said by)?: (?:its \d+ ms of sound go first|its \d+ words, the lamp's name alone, begin it; its sound is not sent again|the name heard in it counts; its sound is not sent again)$"),
]
# #9784: the lamp yielded to a line it spoke over when a yield or an answer cut is journaled within YIELD_WITHIN_S of the
# overlap's start (journal_counts.EVENTS keeps these lines). Report-only: speaking_over_person still counts the line.
YIELD_EVENT = re.compile(r"lamp-voice: a yield(?:'s words came| ended before its words came)"
                         r"|request \d+: \d+ of its answer's \d+ words were played, \d+ ms of it, before it was cut")
YIELD_WITHIN_S = 3.0
UNIX_LINE = re.compile(r"^(\d{9,11}\.\d+)\s+\S+\s+([\w.-]+?)(?:\[(\d+)\])?:\s(.*)$")
PRECISE_LINE = re.compile(r"^(\w{3} +\d+ \d\d:\d\d:\d\d\.\d+)\s+\S+\s+([\w.-]+?)(?:\[(\d+)\])?:\s(.*)$")


class Unit(str):
    """Preserve process identity without changing the existing three-tuple API."""
    def __new__(cls, name, pid=None, boot=None):
        value = str.__new__(cls, name)
        value.pid = pid
        value.boot = boot
        return value


# Keep the saved report vocabulary stable. Translate only the unit and
# the service label at the start of a message, never the person's words.
def journal_event(ts, name, pid, boot, message):
    if name.startswith("pai-"):
        name = "lamp-" + name[4:]
    if message.startswith("pai-"):
        message = "lamp-" + message[4:]
    return ts, Unit(name, pid, boot), message


def parse(lines):
    events = []
    year = datetime.date.today().year
    for raw in lines:
        boot = None
        m = UNIX_LINE.fullmatch(raw.rstrip("\n"))
        if m:
            ts = float(m[1])
            host = raw.split()[1]
            if re.fullmatch(r'boot-[0-9a-f]{32}', host):
                boot = host[5:]
        else:
            m = PRECISE_LINE.fullmatch(raw.rstrip("\n"))
            if not m:
                continue
            ts = datetime.datetime.strptime(f"{year} {m[1]}", "%Y %b %d %H:%M:%S.%f").timestamp()
        events.append(journal_event(ts, m[2], m[3], boot, m[4]))
    return sorted(events, key=lambda e: e[0])


def kind_of(reason):
    if reason in (None, "call", "window", "heard-call", "other", "held"):
        return reason
    if "no line took" in reason or "HEARD_CALL_TAKES_NEXT_LINE" in reason:
        return "heard-call"
    if "lamp-name heard" in reason or "tap" in reason or "computer" in reason:
        return "call"
    if "within 20 s" in reason:
        return "window"
    return "other"


def requests(events):
    reqs = {}
    for ts, unit, msg in sorted(events, key=lambda e: e[0]):
        if unit != "lamp-voice":
            continue
        kind, match = None, None
        for candidate, pattern in GRAMMAR.items():
            match = pattern.fullmatch(msg)
            if match:
                kind = candidate
                break
        if match is None:
            for pattern in STARTS:
                match = pattern.fullmatch(msg)
                if match:
                    kind = "start"
                    break
        if match is None:
            continue
        request_id = int(match[1])
        key = (getattr(unit, "pid", None), request_id)
        q = reqs.setdefault(key, {"id": request_id, "key": key, "first": ts,
            "began": None, "words": None, "heard_at": None, "input_end": None,
            "answered": None, "held": None, "verdicts": [], "audio": [], "first_audio_ms": None})
        if kind == "start":
            if q["began"] is None:
                q["began"] = ts
        elif kind == "heard":
            if q["heard_at"] is None:
                q["heard_at"], q["words"] = ts, int(match[2])
                if match[3] is not None:
                    q["input_end"] = ts - int(match[3]) / 1000.0
        elif kind == "let_out":
            q["verdicts"].append((ts, "answered", "call"))
        elif kind in ("answered", "held"):
            reason = kind_of(match[2]) if kind == "answered" else "held"
            q["verdicts"].append((ts, kind, reason))
            if kind == "held" and "held_by" not in q:   # the first hold's rule, tagged or not (Reviewer 3's P3)
                tag = HELD_BY.search(match[2])   # #10173: the rule's tag, as journal_counts kept it
                q["held_by"] = tag[1] if tag else None
            if q[kind] is None:
                q[kind] = (ts, reason)
        elif kind == "speaker":
            piece = (ts, int(match[3]))
            if piece not in q["audio"]:
                q["audio"].append(piece)
        elif q["first_audio_ms"] is None:
            q["first_audio_ms"] = int(match[2])
    for q in reqs.values():
        q["speech_start"] = min((t for t, duration in q["audio"] if duration > 0), default=None)
        q["speech_end"] = max((t + duration / 1000 for t, duration in q["audio"] if duration > 0), default=None)
    return reqs


def speech_intervals(events, reqs):
    """Estimated speaker-handoff intervals; gaps between pieces stay gaps."""
    intervals = []
    for q in reqs.values():
        merged = []
        for t, duration in sorted(q["audio"]):
            if duration <= 0:
                continue
            end = t + duration / 1000
            if merged and t <= merged[-1][1]:
                merged[-1][1] = max(merged[-1][1], end)
            else:
                merged.append([t, end])
        intervals.extend((a, b, q["key"]) for a, b in merged)
    return sorted(intervals, key=lambda i: (i[0], i[1]))


def pct(xs, p):
    if not xs:
        return None
    xs = sorted(xs)
    k = (len(xs) - 1) * p
    lo, hi = int(k), min(int(k) + 1, len(xs) - 1)
    return round(xs[lo] + (xs[hi] - xs[lo]) * (k - lo), 3)


def _plays(plays, offset):
    if not math.isfinite(offset):
        raise ValueError("clock offset is not finite")
    slots = []
    for index, p in enumerate(plays):
        a, b = float(p["t0"]) + offset, float(p["t1"]) + offset
        if not (math.isfinite(a) and math.isfinite(b) and b >= a):
            raise ValueError("invalid playback interval")
        role = p.get("role", "legacy_b" if p["scene"] == "B" else "line")
        slots.append({"index": index, "a": a, "b": b, "play": p, "role": role,
                      "scored": p.get("scored", role not in ("call", "seed", "warmup"))})
    return sorted(slots, key=lambda x: (x["a"], x["index"]))


def with_heard_starts(reqs):
    """Scene scoring only: a request with no start line starts at its heard line.

    Every start line is conditional on stable (a switch or memory scope), but
    `request N heard K words` is printed on every second-route request. Its
    start is the end of the heard line (heard time minus the ms it reports),
    so the usual boundary/overlap/tail checks still decide ownership.
    """
    for q in reqs.values():
        if q["began"] is None and q["heard_at"] is not None:
            q["began"] = q["input_end"] if q["input_end"] is not None else q["heard_at"]
            q["start_from"] = "heard"
    return reqs


def ownership(reqs, slots, uncertainty=DEFAULT_UNCERTAINTY):
    """Each request has one owner or an explicit unknown/unowned result."""
    if not math.isfinite(uncertainty) or uncertainty < 0:
        raise ValueError("invalid timing uncertainty")
    starts = [p["a"] for p in slots]
    guards = []
    for previous, current in zip(slots, slots[1:]):
        p, before = current["play"], previous["play"]
        # Old files omitted C seed utterances. Do not credit them to the previous row.
        if "role" not in p and p["scene"] == "C" and (
                before["scene"] != "C" or p["i"] // 5 != before["i"] // 5):
            guards.append((previous["b"], current["a"], previous["index"]))
    result = {}
    for key, q in reqs.items():
        t = q["began"]
        record = {"owner": None, "status": "unowned", "reason": "outside_recorded_plays", "possible": []}
        if t is None:
            if q["heard_at"] is not None or q["verdicts"]:
                record.update(status="unknown", reason="missing_request_start")
                record["possible"] = [p["index"] for p in slots if p["a"] <= q["first"] <= p["b"] + TAIL_SECONDS]
            else:
                record["reason"] = "output_only"
            result[key] = record
            continue
        guarded = [i for a, b, i in guards if a <= t < b]
        if guarded:
            record.update(status="unknown", reason="unrecorded_seed", possible=guarded)
            result[key] = record
            continue
        i = bisect.bisect_right(starts, t) - 1
        near = [p["index"] for p in slots if abs(t - p["a"]) <= uncertainty]
        # A start within the clock uncertainty of a play's start is still that play's when the request heard words
        # after the play surely began and no other play could sound from its start to its line's end (#9784: on
        # play-at runs the uncertainty is ~0.4 s and every start line lands 0.3-0.4 s after t0).
        heard_in = [p for p in slots if p["index"] in near and q["words"] and q["input_end"] is not None
                    and q["input_end"] > p["a"] + uncertainty
                    and all(o is p or o["b"] + uncertainty < t or o["a"] - uncertainty > q["input_end"] for o in slots)]
        if len(heard_in) == 1:
            record.update(owner=heard_in[0]["index"], status="owned", reason="request_heard_in_play")
        elif near:
            possible = set(near)
            for position, boundary in enumerate(slots):
                if boundary["index"] in near and position > 0:
                    possible.add(slots[position - 1]["index"])
            record.update(status="unknown", reason="play_boundary", possible=sorted(possible))
        elif i >= 0:
            p = slots[i]
            if any(old["b"] > p["a"] and t < old["b"] for old in slots[:i]):
                record.update(status="unknown", reason="overlapping_plays", possible=[old["index"] for old in slots if old["a"] <= t <= old["b"]])
            elif abs(t - (p["b"] + TAIL_SECONDS)) <= uncertainty:
                record.update(status="unknown", reason="tail_boundary", possible=[p["index"]])
            elif t < p["b"] + TAIL_SECONDS:
                record.update(owner=p["index"], status="owned",
                              reason="request_heard" if q.get("start_from") == "heard" else "request_start")
        result[key] = record
    # A heard line's start is when its line ended, not when its request began,
    # so it cannot be ordered against a start line in the same play.
    for key, record in result.items():
        if record["status"] == "owned" and reqs[key].get("start_from") == "heard" and any(
                other != key and reqs[other].get("start_from") != "heard"
                and (o["owner"] == record["owner"] or record["owner"] in o["possible"])
                for other, o in result.items()):
            record.update(owner=None, status="unknown", reason="heard_start_beside_another_start",
                          possible=[record["owner"]])
    return result


def _verdict(qs, ambiguous=False):
    # A request that heard 0 words ends with no verdict and no audio on stable (#9784): it heard nothing to answer.
    qs = sorted((q for q in qs if q["words"] != 0 or q["verdicts"] or q["audio"]), key=lambda q: q["began"])
    if ambiguous:
        return "unknown", None
    if not qs:
        return "not heard", None
    first = qs[0]
    if not first["verdicts"]:
        return "unknown", first
    if first["verdicts"][0][1] == "answered":
        return "answered", first
    if any(v[1] == "answered" for q in qs for v in q["verdicts"]):
        return "late", first
    return "held", first


def score_played_core(events, plays, offset, uncertainty=DEFAULT_UNCERTAINTY):
    slots = _plays(plays, offset)
    reqs = with_heard_starts(requests(events))
    epochs = {pid: i for i, pid in enumerate(dict.fromkeys(key[0] for key in reqs))}
    owners = ownership(reqs, slots, uncertainty)
    intervals = speech_intervals(events, reqs)
    lines, unscored = [], []
    call_slots = {(s["play"]["scene"], s["play"]["i"]): s for s in slots if s["role"] == "call"}
    for slot in slots:
        p, index, a, b = slot["play"], slot["index"], slot["a"], slot["b"]
        mine = [q for key, q in reqs.items() if owners[key]["owner"] == index]
        first_time = min((q["began"] for q in mine), default=math.inf)
        # A surviving heard/verdict event is not a lower bound on input start.
        # A missing start may precede the earliest fully observed request.
        ambiguous = any(index in v["possible"] and
                        (reqs[k]["began"] is None or reqs[k].get("start_from") == "heard"
                         or reqs[k]["began"] <= first_time)
                        for k, v in owners.items() if v["status"] == "unknown")
        outcome, first = _verdict(mine, ambiguous)
        legacy_b = slot["role"] == "legacy_b"
        if legacy_b:
            outcome, first = "unknown", None
        # A request spanning the call and question is not proof that both were heard, unless it listened to the line's
        # end and heard more words than the call has (#10173: the called name's join, and the coordinator keeping a
        # short call's pause in its utterance, put the line in the call's request; G's room line taken so is the case
        # Reviewer 1's P3 on #10285 asks measured). Then the line's outcome is that request's.
        in_call = None
        if (p["scene"], slot["role"]) in (("B", "question"), ("G", "room_line")) and not mine:
            call = call_slots.get((p["scene"], p["i"]))
            spanning = [q for key, q in reqs.items() if call is not None and owners[key]["owner"] == call["index"]
                        and q["input_end"] is not None and q["input_end"] >= b - uncertainty
                        and q["words"] is not None and q["words"] > call["play"].get("word_count", 99)]
            # No request reaching into the line at all (none starts in it or its tail, none's input ends in it beyond
            # the clock's uncertainty): the lamp opened nothing for it, so it was not heard as a request (#10173: on
            # coreb, 6 of the 15 unknown B/G lines). For a G room line that is the lamp letting room talk go.
            reaching = [q for q in reqs.values()
                        if (q["began"] is not None and a - uncertainty <= q["began"] <= b + TAIL_SECONDS)
                        or (q["input_end"] is not None and q["input_end"] > a + uncertainty
                            and (q["began"] is None or q["began"] <= b + TAIL_SECONDS))
                        or (q["began"] is None and q["input_end"] is None and q.get("first") is not None
                            and a - uncertainty <= q["first"] <= b + TAIL_SECONDS)]
            if spanning and not ambiguous:
                outcome, first = _verdict(spanning)
                in_call = True
            elif not reaching and not ambiguous:
                outcome, first = "not heard", None
                in_call = False
            else:
                outcome = "unknown"
        question_timed = (slot["role"] == "question" and p.get("question_start") == p["t0"]
                          and isinstance(p.get("call_end"), (float, int))
                          and p["call_end"] <= p["question_start"])
        direct = outcome == "answered"
        latency, exclusion = None, None
        if direct and first and first["speech_start"] is not None:
            value = first["speech_start"] - b
            if value < 0:
                exclusion = "before_play_end"
            elif p["scene"] == "B" and not question_timed:
                exclusion = "missing_question_start"
            elif p["scene"] in ("A", "C", "E", "F") or question_timed:
                latency = round(value, 3)
        overlap = None if legacy_b else any(start < b and end > a for start, end, _ in intervals)
        yield_ms = yielded = None
        if overlap:
            began = max(a, min(start for start, end, _ in intervals if start < b and end > a))
            cut = min((ts for ts, unit, msg in events if unit == "lamp-voice" and YIELD_EVENT.search(msg)
                       and 0 <= ts - began <= YIELD_WITHIN_S), default=None)
            yielded = cut is not None
            yield_ms = round((cut - began) * 1000) if yielded else None
        row = {"scene": p["scene"], "i": p["i"], "utterance_id": p.get("utterance_id", index),
               "role": slot["role"], "named": bool(p.get("named")), "expect": p.get("expect", "hold" if p["scene"] in ("D", "G") else "answer"),
               "outcome": outcome, "direct": direct, "why": first["verdicts"][0][2] if first and first["verdicts"] else None,
               "held_by": first.get("held_by") if outcome == "held" and first else None,
               "request_id": first["id"] if first else None, "request_count": len(mine),
               "request_epoch": epochs[first["key"][0]] if first else None,
               "unknown_reason": "missing_B_components" if legacy_b else ("ambiguous_ownership" if ambiguous else None),
               "latency_s": latency, "latency_exclusion": exclusion, "lamp_spoke_over_it": overlap,
               "lamp_yielded": yielded, "lamp_yield_ms": yield_ms,
               "observed_answer_verdicts": sum(q["answered"] is not None for q in mine), "in_the_calls_request": in_call,
               "voice": p.get("voice")}
        (lines if slot["scored"] else unscored).append(row)
    # #10173 (the PM's c7627503646 point 6): whether the body moved for each bare call (B, G) by 1 s after its end:
    # the body's own "gesture called", not the voice's line, is what a person sees answer the name.
    body_moves = sorted(e[0] for e in events if BODY_CALLED.search(e[2]))
    for row in lines:
        if row["scene"] == "B":
            calls = [c for c in unscored if c["scene"] == "B" and c["i"] == row["i"] and c["role"] == "call"]
            row["early_call"] = calls[0]["outcome"] if len(calls) == 1 else "unknown"
        if row["scene"] in ("B", "G"):
            c = call_slots.get((row["scene"], row["i"]))
            row["call_moved_within_1s"] = (None if c is None else
                                           any(c["a"] <= t <= c["b"] + CALL_MOVE_S for t in body_moves))
    def rate(scene):
        selected = [r for r in lines if r["scene"] == scene]
        counts = {name: sum(r["outcome"] == label for r in selected) for name, label in
                  [("ok", "answered"), ("late", "late"), ("held", "held"), ("not_heard", "not heard"), ("unknown", "unknown")]}
        return dict(n=len(selected), pct=round(100 * counts["ok"] / len(selected), 1)
                    if selected and not counts["unknown"] else None, **counts)
    ace = [r["latency_s"] for r in lines if r["scene"] in ("A", "C", "E") and r["latency_s"] is not None]
    b_lats = [r["latency_s"] for r in lines if r["scene"] == "B" and r["latency_s"] is not None]
    room = [r for r in lines if r["scene"] == "D"]
    room_plays = [p for p in slots if p["scored"] and p["play"]["scene"] == "D"]
    room_seconds = max((p["b"] for p in room_plays), default=0) - min((p["a"] for p in room_plays), default=0)
    call_count = sum(r["direct"] and r["why"] in ("call", "heard-call", "other") for r in room)
    rows = {"calls_answered": rate("A"), "call_then_pause_answered": rate("B"),
            "follow_ups_answered": rate("C"), "room_questions_answered": rate("E"), "recall_questions_answered": rate("F"), "room_talk": rate("D"),
            "room_line_after_call": rate("G"),
            "room_talk_unprompted_answers_per_hour": round(call_count * 3600 / room_seconds, 2) if room_seconds > 0 else None,
            "room_talk_window_answers_after_lamp_spoke": sum(r["direct"] and r["why"] == "window" for r in room),
            "room_talk_nonwindow_answers": call_count, "room_talk_lines": len(room),
            "interruptions_lamp_spoke_over_a_line": sum(r["lamp_spoke_over_it"] is True for r in lines),
            "interruption_unknown_lines": sum(r["lamp_spoke_over_it"] is None for r in lines),
            "over_person_yielded": sum(r["lamp_yielded"] is True for r in lines),
            "over_person_talked_on": sum(r["lamp_yielded"] is False for r in lines),
            "latency_s_p50": pct(ace, .5), "latency_s_p90": pct(ace, .9), "latency_n": len(ace),
            "B_latency_s_p50": pct(b_lats, .5), "B_latency_s_p90": pct(b_lats, .9), "B_latency_n": len(b_lats),
            "answered_late": sum(r["outcome"] == "late" for r in lines if r["scene"] in ("A", "B", "C", "E", "F"))}
    rows["B_early_calls"] = {name: sum(r.get("early_call") == name for r in lines if r["scene"] == "B")
                             for name in ("answered", "late", "held", "not heard", "unknown")}
    return {"scoring_version": VERSION, "lines": lines, "unscored_utterances": unscored, "rows": rows,
            "ownership": [{"request_id": q["id"], "request_epoch": epochs[key[0]], **owners[key]}
                          for key, q in reqs.items()],
            "timing_uncertainty_s": uncertainty,
            "latency_boundary": "Mac play process end to journal speaker handoff"}
