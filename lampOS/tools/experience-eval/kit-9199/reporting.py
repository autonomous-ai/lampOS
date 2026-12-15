"""Rescore retained evidence without overwriting original results."""
import hashlib
import json
import math
from pathlib import Path

import score
import journal_counts


def saved_bases(directory):
    return sorted(p.with_suffix("") for p in Path(directory).glob("*.journal"))


def rescore(base):
    base = Path(base)
    journal = base.with_suffix(".journal")
    original = base.with_suffix(".json")
    checkpoint = Path(str(base) + ".plays.json")
    raw = journal.read_bytes()
    events = score.parse(raw.decode("utf-8").splitlines())
    result = {"run": base.name, "journal_sha256": hashlib.sha256(raw).hexdigest(),
              "parsed_events": len(events), "status": "journal_only"}
    if not original.exists() and not checkpoint.exists():
        result["reason"] = "playback_timestamps_missing"
        return result
    source = original if original.exists() else checkpoint
    metadata = source.read_bytes()
    data = json.loads(metadata)
    if journal_counts.INVALID_METADATA.strip() in raw.decode('utf-8').splitlines() and data.get('reminder_context'):
        data['reminder_context'] = {**data['reminder_context'], 'complete': False}
    result["playback_sha256"] = hashlib.sha256(metadata).hexdigest()
    offset = data.get("clock_offset_s")
    if not isinstance(offset, (int, float)) or not math.isfinite(offset) or "plays" not in data:
        result["reason"] = "playback_metadata_incomplete"
        return result
    result.update(score.score_played(events, data["plays"], offset,
                                    uncertainty=data.get("clock_uncertainty_s", .001),
                                    reminder_context=data.get('reminder_context')))
    result["status"] = "scored" if source == original else "checkpoint_rescored"
    result["recorded_utterances"] = len(data["plays"])
    return result


def outcomes(row):
    if not row["n"]:
        return "-"
    return "/".join(str(row[k]) for k in ("ok", "late", "held", "not_heard", "unknown"))


def latency(rows, prefix=""):
    n = rows[prefix + "latency_n"]
    if not n:
        return "-/- (0)"
    return f"{rows[prefix + 'latency_s_p50']:.3f}/{rows[prefix + 'latency_s_p90']:.3f} ({n})"


def corrected_table(results):
    headers = ["Run", "A D/L/H/N/U", "C D/L/H/N/U", "E D/L/H/N/U", "B D/L/H/N/U",
               "B early D/L/H/N/U", "ACE p50/p90 s (n)", "B p50/p90 s (n)",
               "Room D/L/H/N/U", "Room nonwindow/window", "Overlap yes/unknown"]
    rows = []
    for result in results:
        if result["status"] == "journal_only":
            rows.append([result["run"], "JOURNAL ONLY"] + ["unknown"] * (len(headers) - 2))
            continue
        r = result["rows"]
        early = r["B_early_calls"]
        rows.append([result["run"], outcomes(r["calls_answered"]), outcomes(r["follow_ups_answered"]),
                     outcomes(r["room_questions_answered"]), outcomes(r["call_then_pause_answered"]),
                     "/".join(str(early[k]) for k in ("answered", "late", "held", "not heard", "unknown"))
                     if r["call_then_pause_answered"]["n"] else "-",
                     latency(r), latency(r, "B_"), outcomes(r["room_talk"]),
                     f"{r['room_talk_nonwindow_answers']}/{r['room_talk_window_answers_after_lamp_spoke']}"
                     if r["room_talk_lines"] else "-",
                     f"{r['interruptions_lamp_spoke_over_a_line']}/{r['interruption_unknown_lines']}"])
    widths = [max(len(row[i]) for row in [headers] + rows) for i in range(len(headers))]
    fmt = lambda row: " | ".join(value.ljust(width) for value, width in zip(row, widths)).rstrip()
    introduction = [
        "Corrected experience-eval table — experience-score/2",
        "Counts and times only. Original journals, JSON and logs are unchanged.",
        "D/L/H/N/U = direct first-verdict answer / later recovery / held / no attributable request / unknown.",
        "Counts in each cell sum to the number of scored plays; '-' means that scene was not recorded.",
        "Latency: Mac play-process end to first journal speaker handoff, direct answers only; not acoustic onset.",
        "ACE and B latency are separate. Legacy B has no measured component boundaries: all question outcomes",
        "and early-call assignments stay unknown. This is missing evidence, not zero question success.",
        "The earlier manual B audit is a separate method and is not silently imported into this automatic table.",
        "Overlap uses individual speaker-piece interval intersections with recorded utterances, including",
        "speech already underway. Legacy B overlap is unknown because its interval includes a silent pause.",
        "Journal-only rows have no saved play timestamps; counts, latency and overlaps are not reconstructed.",
        "Reminder due-to-speech estimates are omitted: old files lack a verified reminder/output association.",
        "", fmt(headers), "-+-".join("-" * width for width in widths)]
    return "\n".join(introduction + [fmt(row) for row in rows]) + "\n"
