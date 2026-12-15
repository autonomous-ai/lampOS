"""Offline reminder association; input and output contain only identities and times.

Journal units are strings with optional ``boot`` metadata. A boot is never
inferred from a PID. ``offset`` converts Mac playback seconds to lamp seconds.
Counts are lower bounds; rates require fully resolved coverage. ``unknown_count``
counts unresolved occurrences plus run-level coverage obligations, not failures.
"""
import math
import re
from decimal import Decimal


U64 = (1 << 64) - 1
I64_MIN, I64_MAX = -(1 << 63), (1 << 63) - 1
HEX = re.compile(r"[0-9a-f]{32}")
UINT = r"(?:0|[1-9][0-9]{0,19})"
SINT = r"(?:0|-?[1-9][0-9]{0,18})"
DUE = re.compile(
    rf"schedule: reminder due store=([0-9a-f]{{32}}) id=({UINT}) "
    rf"delivery=({UINT}) due_unix_ms=({SINT}) found_unix_ms=({SINT}) why=(new|next|start)")
TURN = re.compile(
    rf"lamp-voice: reminder turn store=([0-9a-f]{{32}}) id=({UINT}) "
    rf"delivery=({UINT}) attempt=({UINT}) started_unix_ms=({UINT}|none) "
    rf"ended_unix_ms=({UINT}) outcome=(said|rung|replaced|dropped)")
LEGACY = re.compile(
    rf"schedule: (timer|reminder) id ({UINT}) delivery ({UINT}) dropped, "
    rf"too late to mean anything \(late_by_ms ({UINT})\); it is not said")
OUTCOMES = ("said", "rung", "replaced", "dropped")
TIMING_PREFIXES = {
    "lamp-schedule": "schedule: reminder due",
    "lamp-voice": "lamp-voice: reminder turn",
}
INVALID_TIMING = {unit: prefix + " invalid counts-only"
                  for unit, prefix in TIMING_PREFIXES.items()}
# 77ca969ffb reminder_waits.rs POLICY_WAITS_AT_MOST_US, plus the evaluation's
# explicit five-second allowance for the next quiet-second admission/settlement.
HOLD_CAP_S, HOLD_MARGIN_S = 120, 5


def parse_event(unit, message):
    """Accept only exact producer grammar, bounds, provenance and local ordering."""
    if not isinstance(message, str):
        return None
    if unit == "lamp-schedule":
        match = DUE.fullmatch(message)
        if match:
            store, ident, delivery, due, found, why = match.groups()
            ident, delivery, due, found = map(int, (ident, delivery, due, found))
            if (max(ident, delivery) > U64 or not I64_MIN <= due <= found <= I64_MAX):
                return None
            return dict(kind="due", store=store, id=ident, delivery=delivery,
                        due_unix_ms=due, found_unix_ms=found, why=why)
        match = LEGACY.fullmatch(message)
        if match:
            _, ident, delivery, late = match.groups()
            ident, delivery, late = map(int, (ident, delivery, late))
            if max(ident, delivery, late) <= U64:
                return dict(kind="legacy_drop", id=ident, delivery=delivery, late_by_ms=late)
    elif unit == "lamp-voice":
        match = TURN.fullmatch(message)
        if match:
            store, ident, delivery, attempt, began, ended, outcome = match.groups()
            ident, delivery, attempt, ended = map(int, (ident, delivery, attempt, ended))
            began = None if began == "none" else int(began)
            if max(ident, delivery, attempt, ended) > U64:
                return None
            if began is not None and not 0 <= began <= ended:
                return None
            if began is None and outcome in ("said", "rung"):
                return None
            return dict(kind="turn", store=store, id=ident, delivery=delivery,
                        attempt=attempt, started_unix_ms=began,
                        ended_unix_ms=ended, outcome=outcome)
    return None


def canonical(unit, message):
    """Keep validated originals or fixed invalid-timing evidence, never words.

    The marker is idempotent so repeated sanitization cannot erase unknown
    coverage and turn a malformed settlement into a proven missed reminder.
    """
    if parse_event(unit, message) is not None:
        return message
    prefix = TIMING_PREFIXES.get(unit)
    if prefix is not None and isinstance(message, str) and message.startswith(prefix):
        return INVALID_TIMING[unit]
    return None


def _seconds(value):
    if type(value) not in (int, float) or not math.isfinite(value):
        raise ValueError("invalid_time")
    return Decimal(str(value))


def _ms(value):
    return Decimal(value) / 1000


def _anchor(expected):
    if expected is None:
        return None
    if type(expected) is not dict or set(expected) != {"id", "delivery", "due_unix_ms"}:
        raise ValueError("invalid_expected")
    if any(type(v) is not int for v in expected.values()):
        raise ValueError("invalid_expected")
    if not (0 <= expected["id"] <= U64 and 0 <= expected["delivery"] <= U64
            and I64_MIN <= expected["due_unix_ms"] <= I64_MAX):
        raise ValueError("invalid_expected")
    return expected


def _relevant(message):
    return isinstance(message, str) and message.startswith((
        "schedule: reminder due", "lamp-voice: reminder turn",
        "schedule: timer id", "schedule: reminder id"))


def _continuity(value):
    if value is None or (type(value) is dict and value.get("complete") is False):
        return None
    if (type(value) is not dict or set(value) != {"boot", "pid", "start", "end", "complete"}
            or not isinstance(value["boot"], str) or not HEX.fullmatch(value["boot"])
            or not isinstance(value["pid"], str) or not re.fullmatch(r"[1-9][0-9]*", value["pid"])
            or type(value["complete"]) is not bool):
        raise ValueError("invalid_continuity")
    left, right = _seconds(value["start"]), _seconds(value["end"])
    if left > right:
        raise ValueError("invalid_continuity")
    return dict(value, start=left, end=right)


def _associate(group):
    """Split a delivery into due occurrences using producer time, never proximity.

    Journal order is irrelevant. A same-time tie across occurrences or an
    impossible why sequence cannot establish a timeline. A start on its own
    can join speech, but does not establish the beginning of a hold lifetime.
    """
    dues = sorted(group["dues"], key=lambda d: (
        d["found_unix_ms"], d["why"] == "start", d["due_unix_ms"]))
    occurrences = {}

    def occurrence(due_ms):
        return occurrences.setdefault(due_ms, dict(
            dues=[], turns={}, conflict=False, replaced=False,
            boundary=False, invalid_stamp=False, unassigned=False))

    previous = None
    conflict = False
    for due in dues:
        current = occurrence(due["due_unix_ms"])
        if previous is not None:
            same = due["due_unix_ms"] == previous["due_unix_ms"]
            if same:
                conflict |= due["why"] != "start"
            else:
                conflict |= (due["why"] != "next"
                             or due["due_unix_ms"] <= previous["due_unix_ms"]
                             or due["found_unix_ms"] <= previous["found_unix_ms"])
                occurrence(previous["due_unix_ms"])["replaced"] = True
        current["dues"].append(due)
        previous = due

    attempts = {}
    unassigned = False
    for turn in group["turns"]:
        boundary = turn["started_unix_ms"]
        if boundary is None:
            boundary = turn["ended_unix_ms"]
        eligible = [d for d in dues if d["found_unix_ms"] <= boundary]
        newest = max((d["found_unix_ms"] for d in eligible), default=None)
        candidates = {d["due_unix_ms"] for d in eligible if d["found_unix_ms"] == newest}
        due_ms = next(iter(candidates)) if len(candidates) == 1 else None
        unassigned |= due_ms is None
        current = occurrence(due_ms)
        current["turns"].setdefault(turn["attempt"], []).append(turn)
        attempts.setdefault(turn["attempt"], []).append(current)

    # The producer ledger allocates a fresh attempt on every prepare/retry;
    # changing due occurrence cannot make conflicting copies of one attempt OK.
    for owners in attempts.values():
        if len(owners) > 1:
            for current in owners:
                current["conflict"] = True
    for current in occurrences.values():
        records = current["dues"] + [t for turns in current["turns"].values() for t in turns]
        current["boundary"] = any(e["boundary"] for e in records)
        current["invalid_stamp"] = any(e["invalid_stamp"] for e in records)
        current["conflict"] |= conflict
        # An unmatched turn might be the missing settlement of this delivery.
        current["unassigned"] = unassigned
    return occurrences


def score(events, plays, offset, *, start, end, pause_start,
          uncertainty=.001, complete=True, expected=None, continuity=None):
    """Join exact boot/store/id/delivery/due keys and conservatively score timing.

    Exposure and pause boundaries are lamp seconds; plays contain Mac t0/t1.
    A definite overlap or delay above 10 + uncertainty is known bad even when
    another measurement is unknown. Non-said attempts never prove delivery.
    Invalid caller configuration raises a fixed ValueError; malformed relevant
    logs instead create unknown coverage without retaining their contents.
    """
    start, end, pause, offset, eps = map(_seconds, (start, end, pause_start, offset, uncertainty))
    if end < start or not start <= pause <= end or eps < 0 or type(complete) is not bool:
        raise ValueError("invalid_exposure")
    expected = _anchor(expected)
    continuity = _continuity(continuity)
    intervals = []
    for play in plays:
        if not isinstance(play, dict) or not {"t0", "t1"} <= play.keys():
            raise ValueError("invalid_play")
        left, right = _seconds(play["t0"]) + offset, _seconds(play["t1"]) + offset
        if right < left:
            raise ValueError("invalid_play")
        if right > left:
            intervals.append((left, right))

    groups, seen, voice_observations = {}, set(), []
    obligations = int(not complete) + int(end == start)
    for ts, unit, message in events:
        # All voice journal records can contradict explicit continuity evidence,
        # even those whose message is outside the reminder grammar.
        if unit == "lamp-voice":
            voice_observations.append((_seconds(ts), getattr(unit, "boot", None),
                                       getattr(unit, "pid", None)))
        if not _relevant(message):
            continue
        ts = _seconds(ts)
        if ts < start - eps or ts > end + eps:
            continue
        boot = getattr(unit, "boot", None)
        boot = boot if isinstance(boot, str) and HEX.fullmatch(boot) else None
        # PIDs and journal ingestion times are not producer event identities.
        signature = (str(unit), boot, message)
        if signature in seen:
            continue
        seen.add(signature)
        event = parse_event(unit, message)
        if event is None or event["kind"] == "legacy_drop":
            obligations += 1
            continue
        key = (boot, event["store"], event["id"], event["delivery"])
        group = groups.setdefault(key, {"dues": [], "turns": []})
        event["boundary"] = not start + eps < ts < end - eps
        stamp = event["found_unix_ms"] if event["kind"] == "due" else event["ended_unix_ms"]
        event["invalid_stamp"] = _ms(stamp) > ts + eps
        group["dues" if event["kind"] == "due" else "turns"].append(event)

    identities = {(boot, store) for boot, store, _, _ in groups}
    changed = len(identities) > 1
    anchored = expected is None or any(
        all(due[name] == value for name, value in expected.items())
        for group in groups.values() for due in group["dues"])
    if not anchored:
        obligations += 1
    if not any(group["dues"] for group in groups.values()):
        obligations += 1

    occurrences = []
    associated = [(key, due_ms, occurrence)
                  for key, group in sorted(groups.items(), key=lambda pair: tuple(
                      "" if v is None else v for v in pair[0]))
                  for due_ms, occurrence in _associate(group).items()]
    for key, due_ms, group in associated:
        boot, store, ident, delivery = key
        turns = [turn for attempt in sorted(group["turns"])
                 for turn in group["turns"][attempt]]
        row = dict(boot=boot, store=store, id=ident, delivery=delivery,
                   due_unix_ms=due_ms,
                   attempt_count=len(group["turns"]),
                   outcomes={outcome: sum(t["outcome"] == outcome for t in turns)
                             for outcome in OUTCOMES},
                   over_talk=None, after_pause_s=None, due_to_speech_s=None,
                   bad=None, missed=False, status="unknown", reason="missing_due")
        occurrences.append(row)
        if boot is None:
            row["reason"] = "missing_boot"
            continue
        if changed:
            row["reason"] = "changed_boot_or_store"
            continue
        if group["conflict"]:
            row["reason"] = "conflicting_event"
            continue
        if not group["dues"]:
            continue
        due = group["dues"][0]
        due_s, found = _ms(due["due_unix_ms"]), _ms(due["found_unix_ms"])
        if not start + eps < due_s < end - eps or group["boundary"]:
            row["reason"] = "exposure_boundary"
            continue
        previous_end = found
        coherent, boundary = found <= end and not group["invalid_stamp"], False
        audio = []
        for turn in turns:
            finished = _ms(turn["ended_unix_ms"])
            began = turn["started_unix_ms"]
            began = _ms(began) if began is not None else None
            coherent &= previous_end <= finished <= end
            if began is not None:
                coherent &= previous_end <= began <= finished
                audio.append((began, finished))
            boundary |= finished >= end - eps
            previous_end = finished
        if not coherent:
            row["reason"] = "incoherent_timing"
            continue
        if boundary:
            row["reason"] = "exposure_boundary"
            continue
        overlap, ambiguous = False, False
        for began, finished in audio:
            if finished == began:
                ambiguous = True
                continue
            for left, right in intervals:
                # Relative clock error translates the whole play interval.
                overlap |= began < right - eps and finished > left + eps
                ambiguous |= began <= right + eps and finished >= left - eps
        row["over_talk"] = True if overlap else None if ambiguous or not turns else False
        said = [t for t in turns if t["outcome"] == "said"]
        if said:
            first = min(_ms(t["started_unix_ms"]) for t in said)
            # A reminder that becomes due after the room paused cannot be late
            # before its own due time.
            delay = max(Decimal(0), first - max(pause, due_s))
            row["after_pause_s"] = float(delay)
            row["due_to_speech_s"] = float(first - due_s)
            late = delay > 10 + eps
            timing_unknown = abs(delay - 10) <= eps or row["over_talk"] is None
            if overlap or late:
                row.update(bad=True, status="bad", reason="over_talk" if overlap else "late_speech")
            elif timing_unknown:
                row["reason"] = "timing_boundary"
            elif not complete:
                row["reason"] = "incomplete_capture"
            else:
                row.update(bad=False, status="ok", reason="said_on_time")
        elif overlap:
            row.update(bad=True, status="bad", reason="over_talk")
        else:
            if group["replaced"]:
                row.update(status="unknown", reason="replaced_by_next")
                continue
            row.update(status="pending", reason="no_said_turn")
            if due["why"] == "start":
                row["reason"] = "unknown_prior_lifetime"
                continue
            deadline = found + HOLD_CAP_S + HOLD_MARGIN_S
            continuous = (continuity is not None and continuity["complete"]
                          and continuity["boot"] == boot
                          and continuity["start"] <= found
                          and continuity["end"] >= deadline
                          and not any(
                              observed_boot != boot or str(pid) != continuity["pid"]
                              for ts, observed_boot, pid in voice_observations
                              if found <= ts <= deadline))
            # Settled non-said attempts have retry/hold semantics not bounded by
            # this no-turn proof. Keep those unknown even after the deadline.
            if (not turns and not group["unassigned"] and complete and continuous
                    and obligations == 0 and anchored
                    and end > deadline + eps):
                row.update(bad=True, missed=True, status="missed", reason="hold_deadline_exceeded",
                           over_talk=None)

    unknown = obligations + sum(
        not row["missed"] and (row["bad"] is None or row["after_pause_s"] is None or row["over_talk"] is None)
        for row in occurrences)
    count = sum(row["bad"] is True for row in occurrences)
    exposure = float(end - start)
    resolved = unknown == 0
    return dict(kind="reminder_association", count=count, unknown_count=unknown,
                complete=resolved, exposure_s=exposure,
                rate_per_hour=count * 3600 / exposure if resolved and exposure else None,
                occurrences=occurrences)
