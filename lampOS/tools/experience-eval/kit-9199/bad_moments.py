"""Pure, count/time-only bad-moment scoring; no I/O or producer imports.

score accepts score_played output with answer_correctness.lines and an explicit
measurement={"duration_s": nonnegative_number, "complete": optional_bool}.
complete=False invalidates the aggregate. Missing exposure is unknown (the
numeric lower bound is zero), never inferred from prompt spans or diagnostics.
Optional integer block_id identifies a paired interleaved block.

Authoritative supplemental evidence has this CLOSED schema::

    measured_bad_moments = {
        "coverage": ["false_wake", "repeat", "reminder"],
        "events": [
            {"kind": "false_wake", "event_id": 1},
            {"kind": "repeat", "event_id": 2, "utterance_id": "utterance-0"},
            {"kind": "reminder", "event_id": 3,
             "over_talk": False, "after_pause_s": 10.1}
        ]
    }

Coverage asserts exhaustive measurement of that category during this exposure;
an empty covered event list proves zero. Events without coverage establish only
a lower bound. Reminder records require both measurements, and count if either
condition fails (over_talk or after_pause_s > 10). IDs are nonnegative integers;
optional utterance_id must match a played line within the measured exposure. Duplicate event IDs identify the
same event across categories and must have consistent utterance association.
An ID-matched reminder with a fully observed, continuous-voice hold deadline may
instead use {"kind":"reminder", "event_id":N, "missed":True}. This is a bad
moment without fabricated speech times. Proven over_talk=True may retain an
unknown after_pause_s (None): either condition alone proves the bad moment.

The warmup scene is accepted only in unscored_utterances, but precedes measured
exposure: it contributes neither overlap evidence nor event associations. Other
unscored utterances (including C seed and B call) contribute overlap evidence
without contributing call, correctness, latency, or direct-answer guard counts.
Rows use the priority in ROWS to assign each categorical event exactly once.
observed_count also reports the row's evidence before cross-row deduplication.
A late answer (first sound > LATE_S) is a categorical row like the others; the seconds past
1.5 s are only reported (late_seconds_past_1_5), never added to the total (#9784). unknown_count counts unresolved line assessments,
or one unresolved run-level coverage obligation; it is NOT a bad-event estimate.
Even an unknown already associated with a known bad utterance blocks completeness.
Correctness qualification is exposed as qualified, first_night_required, unknown,
or not_applicable. Only the explicit qualification="qualified" permits comparison
when correctness is applicable; arbitrary qualification text becomes unknown.
Late answers are eventual answers, not unanswered calls; their direct-rate guard
still fails and absent late-answer timing/correctness remains unknown.

compare takes two lists in matching interleaved block order. Without block_id,
position explicitly defines the pairing; if IDs are used, all pairs require the
same unique integer ID. Each pair must also have equal scored opportunity counts
in every A/B/C/E scene; skipped prompts cannot establish improvement.
Exposure-weighted rates use summed events / summed time.
Guards use pooled per-scene direct counts and pooled ACE latency samples, never
averaged percentages or block medians. Scored results are intended inputs to
compare; outputs retain only fixed codes, counts, numeric IDs, and times.
"""

from decimal import Decimal
import math
import statistics


VERSION = "bad-moments/1"
SCENES = ("A", "B", "C", "E", "F")   # F: #9861's recall questions (scored like A; outside the ACE latency guard)
ROWS = ("calls_not_answered", "wrong_answers", "late_answers",
        "speaking_over_person", "unprompted_room_answers", "reminder",
        "false_wake", "repeat")
MEASURED = ("false_wake", "repeat", "reminder")
OUTCOMES = ("answered", "late", "held", "not heard", "unknown")
# #9784 (First 8 Dec 12:29): a late answer is one whose first sound comes more than LATE_S after the question ends; it
# counts once, like the other rows. The seconds past 1.5 s are reported apart (late_seconds_past_1_5), outside the score.
LATE_S, LATE_FLOOR_S = 5.0, 1.5
# The one-sided 95% upper bound on a Poisson count when none was seen ("rule of three").
ZERO_UPPER = 2.996


def _number(value):
    return type(value) in (int, float) and math.isfinite(value) and value >= 0


def _integer(value):
    return type(value) is int and value >= 0


def _uid(value):
    if not (_integer(value) or (type(value) is str and value)):
        raise ValueError("invalid_utterance_id")
    return value


def _closed(value, required, optional=()):
    if type(value) is not dict or not set(required) <= value.keys() or value.keys() - set(required) - set(optional):
        raise ValueError("invalid_measured_schema")


def _lines(value, *, unscored=False):
    if type(value) is not list:
        raise ValueError("invalid_lines")
    rows = {}
    scenes = (*SCENES, "D", "G", "warmup") if unscored else (*SCENES, "D", "G")   # G (#10108): hold lines like D
    for raw in value:
        if type(raw) is not dict or raw.get("scene") not in scenes:
            raise ValueError("invalid_line")
        uid = _uid(raw.get("utterance_id"))
        outcome = raw.get("outcome", "unknown")
        if outcome not in OUTCOMES:
            raise ValueError("invalid_outcome")
        if "direct" in raw and (type(raw["direct"]) is not bool or raw["direct"] != (outcome == "answered")):
            raise ValueError("inconsistent_direct")
        latency = raw.get("latency_s")
        if latency is not None and not _number(latency):
            raise ValueError("invalid_latency")
        overlap = raw.get("lamp_spoke_over_it")
        if overlap is not None and type(overlap) is not bool:
            raise ValueError("invalid_overlap")
        row = {"scene": raw["scene"], "outcome": outcome,
               "latency_s": latency, "overlap": overlap}
        if uid in rows and rows[uid] != row:
            raise ValueError("conflicting_line")
        rows[uid] = row
    return rows


def _labels(value, lines):
    if value is None:
        return {}
    if type(value) is not dict or type(value.get("lines")) is not list:
        raise ValueError("invalid_answer_correctness")
    labels = {}
    for raw in value["lines"]:
        if type(raw) is not dict:
            raise ValueError("invalid_answer_label")
        uid = _uid(raw.get("utterance_id"))
        verdict = raw.get("verdict")
        if verdict not in ("correct", "wrong", "unknown", "not_answered", "not_applicable"):
            raise ValueError("invalid_answer_verdict")
        if uid not in lines or ("scene" in raw and raw["scene"] != lines[uid]["scene"]):
            raise ValueError("unmatched_answer_label")
        if uid in labels and labels[uid] != verdict:
            raise ValueError("conflicting_answer_label")
        labels[uid] = verdict
    return labels


def _measured(value, lines):
    _closed(value, ("events", "coverage"))
    coverage, events = value["coverage"], value["events"]
    if type(coverage) is not list or any(type(c) is not str or c not in MEASURED for c in coverage):
        raise ValueError("invalid_measured_coverage")
    if len(set(coverage)) != len(coverage) or type(events) is not list:
        raise ValueError("invalid_measured_schema")
    seen, associations, cleaned = {}, {}, []
    for event in events:
        if type(event) is not dict or event.get("kind") not in MEASURED:
            raise ValueError("invalid_measured_kind")
        kind = event["kind"]
        required = (("kind", "event_id", "missed") if "missed" in event else
                    ("kind", "event_id", "over_talk", "after_pause_s")) if kind == "reminder" else ("kind", "event_id")
        _closed(event, required, ("utterance_id",))
        eid = event["event_id"]
        if not _integer(eid):
            raise ValueError("invalid_event_id")
        uid = _uid(event["utterance_id"]) if "utterance_id" in event else None
        if uid is not None and uid not in lines:
            raise ValueError("unmatched_event_utterance")
        if eid in associations and associations[eid] != uid:
            raise ValueError("conflicting_event_association")
        associations[eid] = uid
        bad = True
        if kind == "reminder":
            if "missed" in event:
                if event['missed'] is not True:
                    raise ValueError("invalid_missed_reminder_measurement")
                bad = True
            else:
                known_late = _number(event["after_pause_s"]) and event["after_pause_s"] > 10
                if ((type(event["over_talk"]) is not bool and not (event["over_talk"] is None and known_late)) or
                        not (_number(event["after_pause_s"]) or event["over_talk"] is True and event["after_pause_s"] is None)):
                    raise ValueError("invalid_reminder_measurement")
                bad = event["over_talk"] is True or known_late
        key = (kind, eid)
        if key in seen:
            if seen[key] != event:
                raise ValueError("conflicting_measured_event")
            continue
        seen[key] = event
        cleaned.append((kind, ("utterance", uid) if uid is not None else ("event", eid), bad))
    return set(coverage), cleaned


def score(result):
    """Return conservative row counts, deduplicated totals, exposure, and guards."""
    if result is None:
        result = {}
    if type(result) is not dict:
        raise ValueError("invalid_result")
    block_id = result.get("block_id")
    if "block_id" in result and not _integer(block_id):
        raise ValueError("invalid_block_id")
    exposure = 0
    measurement_complete = True
    exposure_known = "measurement" in result
    if exposure_known:
        _closed(result["measurement"], ("duration_s",), ("complete",))
        measurement_complete = result["measurement"].get("complete", True)
        if type(measurement_complete) is not bool:
            raise ValueError("invalid_measurement_complete")
        exposure = result["measurement"]["duration_s"]
        if not _number(exposure):
            raise ValueError("invalid_exposure")
    lines = _lines(result.get("lines", []))
    unscored = _lines(result.get("unscored_utterances", []), unscored=True)
    if lines.keys() & unscored.keys():
        raise ValueError("duplicate_scored_utterance")
    # Warmup precedes measurement.duration_s, so it cannot add bad moments
    # or accept supplemental associations inside this exposure.
    all_lines = {**lines, **{uid: row for uid, row in unscored.items()
                            if row["scene"] != "warmup"}}
    labels = _labels(result.get("answer_correctness"), lines)
    correctness_applicable = not lines or any(
        row["scene"] in SCENES and row["outcome"] in ("answered", "late", "unknown")
        for row in lines.values())
    qualification = (result.get("answer_correctness") or {}).get("qualification")
    if qualification not in ("qualified", "first_night_required"):
        qualification = "unknown"
    if not correctness_applicable:
        qualification = "not_applicable"
    coverage, events = (_measured(result["measured_bad_moments"], all_lines)
                        if "measured_bad_moments" in result else (set(), []))
    evidence = {name: set() for name in ROWS}
    unknown = dict.fromkeys(ROWS, 0)
    latency_units = 0
    guards = {scene: {"n": 0, "direct": 0, "unknown_count": 0} for scene in SCENES}
    ace_latencies, ace_unknown = [], 0
    for uid, row in lines.items():
        token = ("utterance", uid)
        scene, outcome, latency = row["scene"], row["outcome"], row["latency_s"]
        if scene in SCENES:
            guard = guards[scene]
            guard["n"] += 1
            guard["direct"] += outcome == "answered"
            guard["unknown_count"] += outcome == "unknown"
            if outcome in ("held", "not heard"):
                evidence["calls_not_answered"].add(token)
            elif outcome == "unknown":
                unknown["calls_not_answered"] += 1
            if outcome in ("answered", "late", "unknown"):
                verdict = labels.get(uid)
                if verdict == "wrong":
                    evidence["wrong_answers"].add(token)
                elif verdict != "correct":
                    unknown["wrong_answers"] += 1
                if latency is not None and outcome != "unknown":
                    latency_units += math.floor(max(0, latency - LATE_FLOOR_S))
                    if latency > LATE_S:
                        evidence["late_answers"].add(token)
                else:
                    unknown["late_answers"] += 1
            # The original ACE guard measures direct answers only.
            if scene in ("A", "C", "E"):
                if outcome == "answered" and latency is not None:
                    ace_latencies.append(latency)
                elif outcome in ("answered", "unknown"):
                    ace_unknown += 1
        elif outcome in ("answered", "late"):
            evidence["unprompted_room_answers"].add(token)
        elif outcome == "unknown":
            unknown["unprompted_room_answers"] += 1
    for uid, row in all_lines.items():
        if row["overlap"] is True:
            evidence["speaking_over_person"].add(("utterance", uid))
        elif row["overlap"] is None:
            unknown["speaking_over_person"] += 1
    # Empty/missing played results do not prove any played-category zeros.
    if not lines:
        for name in ROWS[:5]:
            unknown[name] = max(1, unknown[name])
        for guard in guards.values():
            guard["unknown_count"] = 1
        ace_unknown += 1
    has_reminder = (not lines or any(r["scene"] == "D" for r in all_lines.values())
                    or any(kind == "reminder" for kind, _, _ in events))
    for kind in MEASURED:
        unknown[kind] = int(kind not in coverage and (kind != "reminder" or has_reminder))
    for kind, token, bad in events:
        if bad:
            evidence[kind].add(token)
    assigned, rows = set(), {}
    for name in ROWS:
        observed = len(evidence[name])
        count = len(evidence[name] - assigned)
        assigned.update(evidence[name])
        rows[name] = {"known_count": count, "observed_count": observed,
                      "unknown_count": unknown[name], "covered": unknown[name] == 0,
                      "applicable": name != "reminder" or has_reminder}
    lower_bound = sum(row["known_count"] for row in rows.values())
    complete = measurement_complete and all(row["covered"] for row in rows.values())
    return {"version": VERSION, "block_id": block_id, "rows": rows,
            "known_total_lower_bound": lower_bound, "complete": complete,
            "late_seconds_past_1_5": latency_units,
            "total": lower_bound if complete else None,
            "exposure_s": exposure, "exposure_hours": exposure / 3600,
            "exposure_known": exposure_known, "measurement_complete": measurement_complete,
            "correctness_qualification": qualification,
            "total_per_hour": lower_bound * 3600 / exposure if complete and exposure > 0 else None,
            "guards": {"direct": guards, "ace_latency_s": sorted(ace_latencies),
                       "ace_latency_unknown_count": ace_unknown}}


def _aggregate(scores):
    return {"blocks": len(scores), "exposure_s": sum(s["exposure_s"] for s in scores),
            "known_total_lower_bound": sum(s["known_total_lower_bound"] for s in scores),
            "total": sum(s["total"] for s in scores) if all(s["complete"] for s in scores) else None}


def _guards(baseline, new):
    direct, blocked, unknown = {}, False, False
    for scene in SCENES:
        arms = []
        for scores in (baseline, new):
            rows = [s["guards"]["direct"][scene] for s in scores]
            n = sum(r["n"] for r in rows)
            missing = sum(r["unknown_count"] for r in rows)
            arms.append((n, sum(r["direct"] for r in rows), missing))
        (bn, bd, bu), (nn, nd, nu) = arms
        applicable = bool(bn or nn or bu or nu)
        known = bool(bn and nn and not (bu or nu))
        loss = 100 * (bd / bn - nd / nn) if known else None
        # Integer comparison keeps exactly five percentage points within noise.
        regression = 20 * (bd * nn - nd * bn) > bn * nn if known else None
        direct[scene] = {"baseline_n": bn, "new_n": nn, "loss_pp": loss,
                         "regression": regression, "applicable": applicable}
        blocked |= regression is True
        unknown |= applicable and not known
    latencies = [sorted(t for s in arm for t in s["guards"]["ace_latency_s"])
                 for arm in (baseline, new)]
    missing = any(s["guards"]["ace_latency_unknown_count"] for s in baseline + new)
    applicable = any(s["guards"]["direct"][c]["n"] for s in baseline + new for c in ("A", "C", "E")) or missing
    known = all(latencies) and not missing
    medians = [statistics.median(ts) if ts else None for ts in latencies]
    delta = medians[1] - medians[0] if known else None
    regression = (Decimal(str(medians[1])) - Decimal(str(medians[0])) > Decimal("0.2")) if known else None
    blocked |= regression is True
    unknown |= applicable and not known
    return {"direct": direct, "ace_p50": {"baseline_s": medians[0], "new_s": medians[1],
            "increase_s": delta, "regression": regression, "applicable": applicable},
            "status": "unknown" if unknown else "regression" if blocked else "passed"}


def compare(baseline_scores, new_scores):
    """Compare paired blocks; never infer infinity or a victory from zero events."""
    for arm in (baseline_scores, new_scores):
        if type(arm) is not list or any(type(s) is not dict or s.get("version") != VERSION for s in arm):
            raise ValueError("invalid_scores")
    baseline, new = _aggregate(baseline_scores), _aggregate(new_scores)
    for aggregate in (baseline, new):
        total, duration = aggregate["total"], aggregate["exposure_s"]
        aggregate["total_per_hour"] = total * 3600 / duration if total is not None and duration > 0 else None
    out = {"version": VERSION, "status": "undefined", "reason": "unmatched_blocks",
           "baseline": baseline, "new": new, "ratio": None, "hundredfold": None,
           "keep": None, "guards": None}
    if not baseline_scores or len(baseline_scores) != len(new_scores):
        return out
    ids = [[s["block_id"] for s in arm] for arm in (baseline_scores, new_scores)]
    if any(i is not None for arm in ids for i in arm):
        if any(i is None for arm in ids for i in arm) or ids[0] != ids[1] or len(set(ids[0])) != len(ids[0]):
            return out
    if any(base["guards"]["direct"][scene]["n"] != new["guards"]["direct"][scene]["n"]
           for base, new in zip(baseline_scores, new_scores) for scene in SCENES):
        out["reason"] = "unmatched_opportunities"
        return out
    if any(not s["measurement_complete"] for s in baseline_scores + new_scores):
        out["reason"] = "incomplete_measurement"
        return out
    if any(not s["complete"] for s in baseline_scores + new_scores):
        out["reason"] = "unknown_coverage"
        return out
    if any(not s["exposure_known"] or s["exposure_s"] <= 0 for s in baseline_scores + new_scores):
        out.update(status="needs_exposure", reason="missing_exposure")
        return out
    if baseline["total"] == 0 or new["total"] == 0:
        out.update(status="needs_exposure", reason="zero_events")
        if baseline["total"] > 0:
            # #9784: none seen in the new arm bounds its rate, not 0: under ZERO_UPPER events (one-sided 95%, Poisson) over
            # its exposure. So the ratio is at least the baseline rate over that bound, and 100x needs the hours below.
            base_rate = baseline["total"] * 3600 / baseline["exposure_s"]
            out.update(ratio_at_least=base_rate / (ZERO_UPPER * 3600 / new["exposure_s"]),
                       hours_for_hundredfold=100 * ZERO_UPPER / base_rate)
        return out
    if any(s["correctness_qualification"] not in ("qualified", "not_applicable")
           for s in baseline_scores + new_scores):
        out["reason"] = "unqualified_correctness"
        return out
    guard = _guards(baseline_scores, new_scores)
    out["guards"] = guard
    if guard["status"] == "unknown":
        out["reason"] = "unknown_guard"
        return out
    ratio = (baseline["total"] / baseline["exposure_s"]) / (new["total"] / new["exposure_s"])
    out.update(status="defined", reason="regression" if guard["status"] == "regression" else "compared",
               ratio=ratio, hundredfold=ratio >= 100,
               keep=ratio > 1 and guard["status"] == "passed")
    return out
