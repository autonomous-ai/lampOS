"""Join a single played block to its voice-stage timings (#9658).

export reads journalctl -o json on stdin and emits only closed numeric fields.
join accepts the three sibling runner files and an optional stage export. The
operator keeps the run/build/arm, field qualification and hashes in the slot
manifest. This diagnostic does not qualify a room or score a checkpoint.
"""

import argparse
import json
import math
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

from acoustic_report import latency

VOICE = re.compile(r"([0-9]+\.[0-9]+) boot-([0-9a-f]{32}) lamp-voice\[([0-9]+)\]: (.*)")
REQUEST = re.compile(r"lamp-voice second: request ([0-9]+)(?=[ :]) ?(.+)")
# Full matches: fixed lines, rendered-ahead variants and text never enter the export.
EVENTS = {
    "dispatch_marker": r": round 1: task_offered=[yn?] make_offered=[yn?] forced=[a-zA-Z0-9_?]+ "
    r"make_ask=[yn?] sentences=(?:[0-9]+|\?) ask_in=[a-zA-Z0-9_?]+ opening=(?:name|misheard|none|\?)",
    "heard": r"heard [0-9]+ words, the last ([0-9]+) ms after the line ended",
    "first_event": r"chat round 1 first event in ([0-9]+) ms",
    "audio": r"first answer audio ([0-9]+) ms after the words were heard",
    "tts": r"ElevenLabs piece 1: [0-9]+ chars, sent [0-9]+ ms after the words were heard on "
    r"(?:a (?:new|reused) connection|the speech socket opened [0-9]+ ms before); "
    r"its first audio byte ([0-9]+) ms after it went",
}


def export(rows):
    for row in rows:
        if row.get("_SYSTEMD_UNIT") != "lamp-voice.service":
            continue
        request = REQUEST.fullmatch(str(row.get("MESSAGE", "")))
        if not request:
            continue
        for stage, pattern in EVENTS.items():
            event = re.fullmatch(pattern, request[2])
            if event:
                boot, invocation = (
                    row.get("_BOOT_ID"),
                    row.get("_SYSTEMD_INVOCATION_ID"),
                )
                if not all(
                    isinstance(k, str) and re.fullmatch("[0-9a-f]{32}", k)
                    for k in (boot, invocation)
                ):
                    raise ValueError(
                        "matched voice event lacks boot/invocation identity"
                    )
                yield {
                    "boot": boot,
                    "invocation": invocation,
                    "pid": int(row["_PID"]),
                    "request": int(request[1]),
                    "wall_us": int(row["__REALTIME_TIMESTAMP"]),
                    "stage": stage,
                    "elapsed_ms": int(event[1]) if event.lastindex else None,
                }
                break


def classify(raw):
    """Require one worker and one boot in this block. Epoch is local to this file."""
    workers = set()
    events = defaultdict(lambda: defaultdict(list))
    for line in raw.splitlines():
        m = VOICE.fullmatch(line)
        if not m:
            if "lamp-voice[" in line:
                raise ValueError("unrecognized voice journal envelope")
            continue
        request = REQUEST.fullmatch(m[4])
        if not request:
            continue
        identity = (m[2], int(m[3]))
        workers.add(identity)
        req = int(request[1])
        for name, pattern in (
            ("start", r": memory scope .+"),
            (
                "heard",
                r"heard [0-9]+ words(?:, the last [0-9]+ ms after the line ended)?",
            ),
            ("audio", EVENTS["audio"]),
            ("piece", r"piece 1 handed to the speaker: [0-9]+ ms of audio"),
        ):
            if re.fullmatch(pattern, request[2]):
                events[req][name].append(round(float(m[1]) * 1_000_000))
    return workers, events


def join(run, journal, plays_file, sidecar):
    for k in ("plays", "play_schema", "clock_offset_s", "clock_uncertainty_s"):
        if k not in plays_file or plays_file[k] != run.get(k):
            raise ValueError(f"raw run and play file disagree on {k}")
    if (
        run.get("mode") != "played"
        or run.get("scoring_version") != "experience-score/2"
        or run["play_schema"] != "experience-plays/2"
    ):
        raise ValueError("expected sibling played-run files")
    workers, events = classify(journal)
    offset, uncertainty = run["clock_offset_s"], run["clock_uncertainty_s"]
    clock_ok = all(
        type(v) in (int, float) and math.isfinite(v) for v in (offset, uncertainty)
    )
    healthy = (
        run.get("journal_capture_complete") is True
        and run.get("journal_unmatched_lines") == 0
        and run.get("measurement", {}).get("complete") is True
        and clock_ok
        and 0 <= uncertainty <= 0.1
    )
    plays = defaultdict(list)
    for i, play in enumerate(run["plays"]):
        plays[play["utterance_id"]].append(i)
    owners = defaultdict(list)
    for owner in run["ownership"]:
        owners[(owner["request_epoch"], owner["request_id"])].append(owner)
    by_request = defaultdict(list)
    for stage in sidecar:
        by_request[(stage["boot"], stage["pid"], stage["request"])].append(stage)
    lines = run["lines"]
    ids = Counter(line.get("utterance_id") for line in lines)
    requests = Counter(
        (line.get("request_epoch"), line.get("request_id")) for line in lines
    )
    for line in lines:
        uid = line.get("utterance_id")
        key = (line.get("request_epoch"), line.get("request_id"))
        result = {
            "utterance_id": uid,
            "outcome": line.get("outcome"),
            "status": "unattributed",
        }
        if not healthy or len(workers) != 1:
            yield dict(result, status="incomplete_clock_or_mixed_lifecycle")
            continue
        if (
            len(plays[uid]) != 1
            or ids[uid] != 1
            or requests[key] != 1
            or len(owners[key]) != 1
        ):
            yield result
            continue
        i = plays[uid][0]
        owner = owners[key][0]
        play = run["plays"][i]
        if (
            key[0] != 0
            or type(key[1]) is not int
            or owner["owner"] != i
            or owner["status"] != "owned"
            or play.get("expect") != "answer"
            or play.get("scored") is not True
            or line.get("direct") is not True
            or line.get("request_count") != 1
            or line.get("unknown_reason")
            or line.get("outcome") != "answered"
        ):
            yield result
            continue
        stamps = events[key[1]]
        if any(len(stamps[k]) != 1 for k in ("start", "heard", "audio", "piece")):
            yield dict(result, status="missing_or_duplicate_lifecycle_event")
            continue
        interval, reason = latency(line.get("acoustic"))
        if interval is None:
            yield dict(result, status=reason)
            continue
        mic = line["acoustic"]
        ask = mic["origin_mac_s"] + mic["ask_end"] / mic["rate"]
        word = mic["origin_mac_s"] + mic["answer_start"] / mic["rate"]
        heard, audio, piece = (stamps[k][0] for k in ("heard", "audio", "piece"))
        # Same search bounds as acoustic_capture.search_window; this CLI only
        # uses the standard library. Reject a journal from a different block.
        handoff = audio / 1e6 - offset
        in_window = handoff - 0.2 - uncertainty <= word <= handoff + 1.5 + uncertainty
        if not (
            in_window
            and play["t0"] <= ask <= play["t1"] + 0.3
            and stamps["start"][0] <= heard <= audio <= piece
        ):
            yield dict(result, status="inconsistent_boundaries")
            continue
        boot, pid = next(iter(workers))
        result.update(
            boot=boot,
            pid=pid,
            request_id=key[1],
            acoustic_ms=round(interval * 1000, 3),
            clock_uncertainty_ms=round(uncertainty * 1000, 3),
            ask_end_to_heard_ms=round((heard / 1e6 - offset - ask) * 1000, 3),
            heard_to_audio_emit_ms=(audio - heard) / 1000,
            audio_emit_to_answer_onset_ms=round(
                (word + offset - audio / 1e6) * 1000, 3
            ),
        )
        rows = by_request[boot, pid, key[1]]
        stages = defaultdict(list)
        for row in rows:
            stages[row["stage"]].append(row)
        # Absolute stamps of BOTH common events bind the separate export to this run.
        # A repeated invocation/PID/request or a duplicate event is ambiguous.
        if (
            len({s["invocation"] for s in rows}) != 1
            or any(len(values) != 1 for values in stages.values())
            or any(
                len(stages[k]) != 1 or stages[k][0]["wall_us"] != stamp
                for k, stamp in (("heard", heard), ("audio", audio))
            )
        ):
            yield dict(result, status="acoustic_only_no_unique_stage_export")
            continue
        final_ms = stages["heard"][0]["elapsed_ms"]
        result.update(
            invocation=rows[0]["invocation"],
            finalize_elapsed_ms=final_ms,
            ask_end_to_finalize_start_estimate_ms=round(
                result["ask_end_to_heard_ms"] - final_ms, 3
            ),
        )
        first, tts = stages.get("first_event"), stages.get("tts")
        if (
            not first
            or not tts
            or not heard <= first[0]["wall_us"] <= tts[0]["wall_us"] <= audio
        ):
            yield dict(
                result, status="acoustic_only_missing_or_unordered_backend_stages"
            )
            continue
        event = first[0]["wall_us"]
        result.update(
            status="joined",
            heard_to_first_event_ms=(event - heard) / 1000,
            first_event_to_audio_emit_ms=(audio - event) / 1000,
            tts_send_to_first_byte_ms=tts[0]["elapsed_ms"],
        )
        marker = stages.get("dispatch_marker")
        if marker and heard <= marker[0]["wall_us"] <= event:
            result["heard_to_round_marker_ms"] = (marker[0]["wall_us"] - heard) / 1000
            result["round_marker_to_first_event_ms"] = (
                event - marker[0]["wall_us"]
            ) / 1000
        yield result

    for uid, indices in plays.items():
        if uid not in ids and any(
            run["plays"][i].get("scored") is True for i in indices
        ):
            yield {
                "utterance_id": uid,
                "outcome": None,
                "status": "missing_scored_line",
            }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    cmds = parser.add_subparsers(dest="command", required=True)
    cmds.add_parser("export")
    sub = cmds.add_parser("join")
    for name in ("run", "journal", "plays"):
        sub.add_argument(name, type=Path)
    sub.add_argument("--stages", type=Path)
    args = parser.parse_args()
    if args.command == "export":
        rows = export(json.loads(line) for line in sys.stdin)
    else:
        rows = join(
            json.loads(args.run.read_text()),
            args.journal.read_text(),
            json.loads(args.plays.read_text()),
            [json.loads(line) for line in args.stages.read_text().splitlines()]
            if args.stages
            else [],
        )
    for row in rows:
        print(json.dumps(row, allow_nan=False))


if __name__ == "__main__":
    main()
