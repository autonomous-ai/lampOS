"""Counts and timings only, for the holder. python3.12 -I room_marks.py SCORER_DIR KIT_DIR"""
from bisect import bisect_right
import hashlib
import json
import sys
from pathlib import Path

scorer, kit = map(Path, sys.argv[1:])
pin = "96838866cf348f09f0049c5e79b2db42adda4cffc9b039a0cc72e19417a4dad0"
if hashlib.sha256((scorer / "score.py").read_bytes()).hexdigest() != pin:
    raise SystemExit("expected scorer 5657c4f81")
sys.path.insert(0, str(scorer.resolve()))
import score

def mixed_publishers(folder, plays):
    """Publisher identity is scoped to a topic. Include filtered timing heartbeats."""
    starts = [play["start"] for play in plays]
    publishers = [{} for _ in plays]
    mixed = set()
    for path in (folder / "bus").glob("voice_*.jsonl"):
        with path.open("rb") as stream:
            for line in stream:
                rec = json.loads(line)
                if "declaration" in rec:
                    continue
                h = rec["header"]
                topic = h["topic"]
                if not topic.startswith("voice/"):
                    continue
                at = h["at_unix_ms"] * 1000
                i = bisect_right(starts, at) - 1
                if i < 0 or at > plays[i]["end"] + 25_000_000:
                    continue
                boot = h["boot"]
                if not isinstance(boot, str) or not boot or publishers[i].setdefault(topic, boot) != boot:
                    mixed.add(i)
    return mixed


def export(recognize):
    folder = kit / "s0"
    plays, unplayed = score.ledger(kit, "s0")
    groups = score.bus_by_play(folder, plays)
    rows, candidates, keys = [], [], set()
    mixed = mixed_publishers(folder, plays)
    # score.audio_windows checks the mic publisher and both sequences within
    # each selected acoustic window, together with monotonic audio continuity.
    room = folder / "audio1/mic1_audio.jsonl"
    for i, (play, group) in enumerate(zip(plays, groups, strict=True)):
        for h, verdict in group["voice/turn"]:
            if verdict.get("verdict") != "answered":
                continue
            req = verdict["request"]
            key = h["boot"], h["seq"]
            if key in keys:
                raise ValueError("duplicate verdict key")
            keys.add(key)
            row = dict(play=play["n"], clip=play["id"], boot=h["boot"], verdict_seq=h["seq"],
                       request=req, cohort=play["cohort"])
            rows.append(row)
            own = [e for hdr, e in group["voice/exchange"]
                   if e.get("request") == req]
            if len(own) == 1 and i not in mixed and not group["incomplete"]:
                row["route_offsets_ms"] = {k:own[0].get(k) for k in
                    ("words_ms","cue_ms","chat_first_ms","first_answer_audio_ms")}
            reason, anchor = score.attribution(group)
            if not reason and i in mixed:
                reason = "mixed_bus_boot"
            if not reason and (not play["whole"] or not play["clear"] or play["person_detected"]):
                reason = "partial_busy_or_occupied"
            if not reason and not room.is_file():
                reason = "missing_room_recording"
            if not reason and play["cohort"] == "noncall":
                reason = "answered_noncall"
            if reason:
                row["reason"] = reason
                continue
            row["session"] = group["voice/playout"][0][1]["session_id"]
            row["receipt"] = score.question_receipt(group, play["script"])
            start = play["start"] - 650_000
            end = min(start + 24_900_000, play["end"] + 16_000_000)
            if i + 1 < len(plays):
                end = min(end, plays[i+1]["start"] - 650_000)
            candidates.append((row,play,anchor,(start,end)))
    # Keep verdicts that could not be joined to any play in the ledger.
    verdicts = folder / "bus/voice_turn.jsonl"
    if verdicts.is_file():
        for h, payload in score.records(verdicts, "voice/turn"):
            v = json.loads(payload)
            if v.get("verdict") == "answered" and (h["boot"],h["seq"]) not in keys:
                rows.append(dict(boot=h["boot"],verdict_seq=h["seq"],request=v["request"],
                                 reason="outside_play_window"))
    if candidates:
        windows = score.audio_windows(room, (r[-1] for r in candidates), "mic1/audio", wall=True)
        for (row, play, (stamp,texts,_,_), _), (reason,origin,pcm) in zip(candidates,windows,strict=True):
            ref = kit / "clips" / (play["id"] + ".wav")
            if reason or not ref.is_file():
                row["reason"] = reason or "missing_reference"
                continue
            result = score.score_audio(pcm, origin, ref, stamp, recognize,
                        lambda tokens: score.answer_prefix(tokens,texts,play["script"]),
                        direct=lambda tokens: score.direct_answer(play["script"]," ".join(tokens)))
            row["reason"] = result["reason"]
            if row["reason"] == "measured":
                row["room_first_answer_us"] = stamp + round(result["playout_to_word_ms"] * 1000)
                row["room_last_input_us"] = row["room_first_answer_us"] - round(result["latency_ms"] * 1000)
                row["direct"] = bool(result["direct"] and texts and score.direct_answer(play["script"],texts[0]))
    return dict(segment="s0",scorer="5657c4f81",played=len(plays),unplayed=unplayed,answered=rows)

with score.local_reader() as reader:
    print(json.dumps(export(reader), separators=(",",":")))
