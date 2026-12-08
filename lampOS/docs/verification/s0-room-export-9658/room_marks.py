"""Counts and timings only, for the holder. python3.12 -I room_marks.py SCORER_DIR KIT_DIR"""
from bisect import bisect_right
from collections import Counter
import hashlib
import json
import sys
from pathlib import Path

args = sys.argv[1:]
census = len(args) == 3 and args[0] == "--gap-census"
if not census and len(args) != 2:
    raise SystemExit("usage: room_marks.py [--gap-census] SCORER_DIR KIT_DIR")
scorer, kit = map(Path, args[1:] if census else args)
pin = "96838866cf348f09f0049c5e79b2db42adda4cffc9b039a0cc72e19417a4dad0"
if hashlib.sha256((scorer / "score.py").read_bytes()).hexdigest() != pin:
    raise SystemExit("expected scorer 5657c4f81")
if census:
    helpers = {
        "acoustic.py": "cd00f3c4111aed891ceb9e31bdc6d7511d82327b5c707c58ffe81ecbb42ac1f8",
        "kr3_room.py": "69b98e73e983ba844e709a0145a38c18ae5d0da7c266d157083d4dd28d68b015",
        "kr3_decode.py": "e7c43b297e26d86d8a22a7100466c04c8eedf6bd2436ca4f5c96f5f656823464",
    }
    if any(hashlib.sha256((scorer / file).read_bytes()).hexdigest() != digest
           for file, digest in helpers.items()):
        raise SystemExit("gap census requires the pinned scorer helpers")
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


def clean_prefixes(room, windows):
    """Locate the first isolated source skip. Keep only original samples before it."""
    stream = iter(score.records(room, "mic1/audio"))
    item = next(stream, None)
    for start, end in windows:
        previous = first_gap_end = None
        compatible = True
        while item is not None and item[0]["at_unix_ms"] * 1000 <= end:
            h, payload = item
            item = next(stream, None)
            wall = h["at_unix_ms"] * 1000
            if wall < start:
                continue
            metadata, pcm = payload.split(b"\n", 1)
            info = json.loads(metadata)
            if (h["enc"] != "json+pcm" or h["source"] != "ears" or
                    info["sample_format"] != "S16LE" or info["sample_rate"] != 16000 or
                    info["channels"] != 1 or len(pcm) != 640):
                compatible = False
            block = info["sequence"]
            if previous is not None:
                old, old_block = previous
                dt = h["at_us"] - old["at_us"]
                step = block - old_block
                if (h["boot"] != old["boot"] or h["seq"] != old["seq"] + 1 or
                        h["at_unix_ms"] < old["at_unix_ms"]):
                    compatible = False
                if step == 2 and 35_000 <= dt <= 45_000:
                    before = old["at_unix_ms"] * 1000
                    if first_gap_end is None:
                        first_gap_end = before
                    if wall <= before:
                        compatible = False
                elif step != 1 or dt < 0 or abs(dt - 20_000) > 80_000:
                    compatible = False
            previous = h, block
        yield (start, first_gap_end) if compatible and first_gap_end is not None and first_gap_end > start else None


def finished_before_gap(pcm, origin, heard, ends, texts, recognize):
    """Require a complete playout and two full-utterance reads before the first loss."""
    if len(texts) != 1 or not ends or recognize is None:
        return False
    expected = score.spoken_tokens(score.words(texts[0]))
    if not expected:
        return False
    sample_end = origin + len(pcm) * 1_000_000 // 16000
    if sample_end < max(heard + 1_100_000, max(ends) + 350_000):
        return False
    at = round((heard - origin) * 16000 / 1e6)
    start = max(0, at - 1920)
    # Two strictly nested continuous contexts. Both end beyond the last
    # published playout. Neither can use a sample across the source skip.
    for stop in (len(pcm), len(pcm) - 2560):
        tokens = recognize(pcm[start:stop])
        if not tokens or any(not (0.65 <= prob <= 1.0) for _, _, prob in tokens):
            return False
        if score.spoken_tokens([word for word, _, _ in tokens]) != expected:
            return False
    return True


def measure_room(row, play, anchor, window, recognize, *, prefix=False, ends=()):
    reason, origin, pcm = window
    ref = kit / "clips" / (play["id"] + ".wav")
    if reason or not ref.is_file():
        return reason or "missing_reference"
    stamp, texts, _, _ = anchor
    sample_end = origin + len(pcm) * 1_000_000 // 16000
    # The unchanged scorer searches through stamp + 1.6 s and decodes up
    # to five seconds beyond the candidate word for independent verification.
    if prefix and sample_end < stamp + 1_600_000:
        return "search_incomplete"
    result = score.score_audio(pcm, origin, ref, stamp, recognize,
                lambda tokens: score.answer_prefix(tokens,texts,play["script"]),
                direct=lambda tokens: score.direct_answer(play["script"]," ".join(tokens)))
    if result["reason"] == "measured":
        heard = stamp + round(result["playout_to_word_ms"] * 1000)
        short = prefix and sample_end < heard + 5_020_000
        if short and not finished_before_gap(pcm, origin, heard, ends, texts, recognize):
            return "word_context_incomplete_or_unconfirmed"
        row["room_first_answer_us"] = heard
        row["room_last_input_us"] = heard - round(result["latency_ms"] * 1000)
        row["direct"] = bool(result["direct"] and texts and score.direct_answer(play["script"],texts[0]))
        if prefix:
            row["acoustic_basis"] = "complete_answer_prefix" if short else "continuous_prefix"
    return result["reason"]


def prefix_bands(last_wall, play, stamp, window):
    # Wall selects the play. Only the PCM sample clock locates the search interval.
    wall_band = ("before_play" if last_wall < play["start"] else
                 "during_play" if last_wall <= play["end"] else "after_play")
    reason, origin, pcm = window
    if reason:
        return wall_band, "unknown"
    end = origin + len(pcm) * 1_000_000 // 16000
    if origin > stamp - 300_000:
        return wall_band, "starts_after_search_start"
    if end <= stamp - 300_000:
        return wall_band, "ends_before_search"
    return wall_band, "ends_within_search" if end < stamp + 1_600_000 else "covers_search"


def export(recognize):
    if census and recognize is None:
        raise SystemExit("gap census requires the pinned local word reader")
    gap_counts = Counter()
    full_gaps = 0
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
            # Restrict the whole-utterance exception to independently scheduled
            # cue-free audio and playout records with ordered numeric clocks.
            playout = [e for _, e in group["voice/playout"]]
            ends = tuple(e["end_us"] for e in playout) if anchor[3] and all(
                type(e.get("end_us")) is int and type(e.get("start_us")) is int
                and 0 <= e["start_us"] <= e["end_us"] for e in playout
            ) else ()
            candidates.append((row,play,anchor,ends,(start,end)))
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
        retry = []
        for candidate, window in zip(candidates, windows, strict=True):
            row, play, anchor, _, _ = candidate
            row["reason"] = measure_room(row, play, anchor, window, recognize)
            if row["reason"] == "capture_gap":
                retry.append(candidate)
        full_gaps = len(retry)
        if retry:
            prefixes = clean_prefixes(room, (r[-1] for r in retry))
            eligible = [(r, w) for r, w in zip(retry, prefixes, strict=True) if w is not None]
            if census and len(eligible) < full_gaps:
                gap_counts["unknown", "unknown", "no_compatible_prefix"] = full_gaps - len(eligible)
            if eligible:
                selected = score.audio_windows(room, (w for _, w in eligible), "mic1/audio", wall=True)
                for ((row, play, anchor, ends, _), prefix), window in zip(eligible, selected, strict=True):
                    result = measure_room(row, play, anchor, window, recognize, prefix=True, ends=ends)
                    if result == "measured":
                        row["reason"] = "measured"
                    if census:
                        wall, search = prefix_bands(prefix[1], play, anchor[0], window)
                        gap_counts[wall, search, row.get("acoustic_basis", result)] += 1
    if census:
        if sum(gap_counts.values()) != full_gaps:
            raise ValueError("gap census did not conserve the full-window gaps")
        return dict(answered=len(rows), full_window_gaps=full_gaps,
                    remaining_gaps=sum(row["reason"] == "capture_gap" for row in rows),
                    measured=sum(row["reason"] == "measured" for row in rows),
                    bins=[dict(last_good_wall=wall, search_coverage=search, prefix_result=result, count=n)
                          for (wall, search, result), n in sorted(gap_counts.items())])
    return dict(segment="s0",scorer="5657c4f81",played=len(plays),unplayed=unplayed,answered=rows)

with score.local_reader() as reader:
    print(json.dumps(export(reader), separators=(",",":")))
