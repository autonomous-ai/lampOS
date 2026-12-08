"""Score one dbda played-run segment. Usage: python3.12 -I score.py KIT_DIR s0|c"""

import argparse
import base64
import csv
import json
import math
import os
import re
import subprocess
import sys
from bisect import bisect_right
from collections import Counter, defaultdict
from contextlib import contextmanager
from pathlib import Path

# Set native-library limits before numpy/scipy initialize their thread pools.
for variable in (
    "OPENBLAS_NUM_THREADS",
    "VECLIB_MAXIMUM_THREADS",
    "OMP_NUM_THREADS",
    "MKL_NUM_THREADS",
):
    os.environ[variable] = "2"
sys.path.insert(0, str(Path(__file__).resolve().parent))
import itertools

from kr3_room import audio_windows, records, score_audio, words


def tsv(path):
    with path.open(newline="") as f:
        return list(csv.DictReader(f, delimiter="\t"))


def index(rows):
    result = {int(r["n"]): r for r in rows}
    if len(result) != len(rows):
        raise ValueError("duplicate playlist index")
    return result


def ledger(kit, segment):
    playlist = index(tsv(kit / "live-playlist.tsv"))
    scripts = index(tsv(kit / "scripts.tsv"))
    planned = {n for n in playlist if segment == "c" or n <= 80}
    actual = tsv(kit / f"plays-{segment}.tsv")
    played = index(actual)
    if set(played) - planned or list(played) != sorted(played):
        raise ValueError("play ledger outside segment or out of order")
    rows = []
    for n, play in sorted(played.items()):
        label = playlist[n]["label"]
        key = play["id"]
        if key != playlist[n]["id"] or not re.fullmatch(r"[0-9]+", key):
            raise ValueError("clip identity mismatch")
        cohort = "noncall"
        if label == "call":
            script = scripts[n]
            if script["id"] != key or script["label"] != label:
                raise ValueError("script identity mismatch")
            cohort = script["cohort"]
            if cohort not in {"question", "short", "bare_greeting"}:
                raise ValueError("unknown call cohort")
        offset = int(play["lamp_minus_mac_ns"])
        start, end = [(int(play[k]) + offset) // 1000 for k in ("start_ns", "end_ns")]
        if start >= end or (rows and start <= rows[-1]["end"]):
            raise ValueError("overlapping or invalid ledger timestamps")
        rows.append(
            {
                "n": n,
                "id": key,
                "cohort": cohort,
                "start": start,
                "end": end,
                "script": scripts[n]["text"] if label == "call" else "",
                "whole": play["ended"] == "whole",
                "clear": play["state_at_start"].lower() == "resting",
                "person_detected": play.get("face_in_play", "").lower()
                in {"yes", "true", "1", "present"},
            }
        )
    return rows, len(planned - set(played))


def bus_by_play(folder, rows):
    starts = [r["start"] for r in rows]
    out = [defaultdict(list) for r in rows]
    for topic in (
        "voice/turn",
        "voice/heard",
        "voice/said",
        "voice/timing",
        "voice/playout",
        "voice/exchange",
    ):
        path = folder / "bus" / (topic.replace("/", "_") + ".jsonl")
        if not path.is_file():
            continue
        previous = None
        for head, payload in records(path, topic):
            at = head["at_unix_ms"] * 1000
            i = bisect_right(starts, at) - 1
            if previous is not None and topic != "voice/timing":
                old_i, boot, seq = previous
                if boot != head["boot"] or seq + 1 != head["seq"]:
                    # A missing run of events can span several playlist entries.
                    for affected in range(max(0, old_i), i + 1):
                        out[affected]["incomplete"].append(topic)
            previous = (i, head["boot"], head["seq"])
            if i < 0 or at > rows[i]["end"] + 25_000_000:
                continue
            body = json.loads(payload)
            if topic == "voice/timing" and body.get("event") in ("heartbeat", "state"):
                continue
            out[i][topic].append((head, body))
    return out


def attribution(group):
    if group["incomplete"]:
        return "incomplete_bus_window", None
    verdicts = [e for h, e in group["voice/turn"]]
    if len(verdicts) != 1:
        return "multiple_verdicts" if verdicts else "no_verdict", None
    request = verdicts[0]["request"]
    if verdicts[0]["verdict"] != "answered":
        return "held_back", None

    def own(topic):
        return [e for h, e in group[topic] if e.get("request") == request]

    exchange = own("voice/exchange")
    if len(exchange) != 1 or exchange[0].get("first_answer_audio_ms") is None:
        return "no_unique_answer_audio", None
    timing = own("voice/timing")
    schedules = [e for e in timing if e.get("first_audio_us") is not None]
    played = [e for h, e in group["voice/playout"]]
    if not played:
        return "unattributed_playout", None
    session = played[0]["session_id"], played[0]["turn"]
    if any(
        (e["request"], e["session_id"], e["turn"]) != (request, *session)
        for e in played
    ):
        return "unattributed_playout", None
    if any((e["session_id"], e["turn"]) != session for e in schedules):
        return "ambiguous_session", None
    if any(e.get("event") in ("cancelled", "interrupted") for e in timing):
        return "interrupted", None
    # A repeated scheduled event can revise the very same first output.
    # Different bursts/cues are ambiguous without a fresh, word-specific anchor.
    stamps = [e["first_audio_us"] for e in schedules]
    if stamps and max(stamps) - min(stamps) > 120_000:
        return "ambiguous_schedule", None
    anchor = stamps[-1] if stamps else played[0]["start_us"]
    cue_ms = exchange[0].get("cue_ms")
    if cue_ms is not None:
        # Timing may describe the cue itself. A separated playout burst must
        # agree with the independent cue-to-answer packet interval as well.
        expected = anchor + (exchange[0]["first_answer_audio_ms"] - cue_ms) * 1000
        later = [
            cur["start_us"]
            for prev, cur in itertools.pairwise(played)
            if cur["start_us"] - prev["end_us"] >= 250_000
            and abs(cur["start_us"] - expected) <= 200_000
        ]
        if len(later) != 1:
            return "multiple_onsets_or_wait_cue", None
        anchor = later[0]
    said = own("voice/said")
    # voice/said carries text pieces, including unfinished pieces, in order.
    texts = (
        ["".join(e["text"] for e in said)] if said and said[-1].get("finished") else []
    )
    # A playout interval near the scheduled start must corroborate the schedule.
    if not any(
        e["start_us"] - 120_000 <= anchor <= e["end_us"] + 120_000 for e in played
    ):
        return "unconfirmed_schedule", None
    return None, (anchor, texts, exchange[0], bool(stamps) and cue_ms is None)


def number_pair(values):
    ordered = sorted(values)
    return [
        ordered[math.ceil(len(ordered) * q) - 1] if ordered else None
        for q in (0.5, 0.9)
    ]


# Opening phrases which can precede an answer or be the whole reply on a failure.
# Abstain on these; the report retains their counts in the question denominator.
FILLER = re.compile(
    r"^(sorry|still slow|i can't|i cannot|i couldn't|i don't know|"
    r"my thoughts|hmm?|mm|okay|ok|sure|of course|let me|give me|one moment|"
    r"just a|hang on|good question|i'll check|i will check|checking|hey|hello|hi|"
    r"i'm here|yes i'm listening|how can i help)\b"
)


SMALL_NUMBERS = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
]
TENS = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"]


def spoken_tokens(tokens):
    normalized = []
    for token in tokens:
        if token.isdecimal() and len(token) <= 2 and str(int(token)) == token:
            number = int(token)
            if number >= 20:
                normalized.append(TENS[number // 10 - 2])
                if number % 10:
                    normalized.append(SMALL_NUMBERS[number % 10])
            else:
                normalized.append(SMALL_NUMBERS[number])
        else:
            normalized.append(token)
    return normalized


def speech_content(text):
    tokens = spoken_tokens(words(text))
    if tokens[:1] in (["hey"], ["ok"], ["okay"], ["hello"], ["hi"]):
        tokens = tokens[1:]
    if tokens[:1] == ["lamp"]:
        tokens = tokens[1:]
    return tokens


def question_receipt(group, script):
    expected = speech_content(script)
    requests = {e["request"] for _, e in group["voice/turn"]}
    finals = [
        speech_content(e["text"])
        for _, e in group["voice/heard"]
        if e.get("finished") and e.get("text") and e.get("request") in requests
    ]
    if len(finals) != 1 or not expected:
        return "unverified_question"
    if finals[0] == expected:
        return "complete_question"
    if finals[0] and finals[0] == expected[: len(finals[0])]:
        return "possible_input_cutoff"
    return "different_recognized_words"


def answer_prefix(heard, texts):
    if len(texts) != 1:
        return False
    expected = spoken_tokens(words(texts[0]))
    if not expected or FILLER.match(" ".join(expected)):
        return False
    count = min(3, len(expected))
    return spoken_tokens(heard)[:count] == expected[:count]


# A matching transcript proves which reply started. Only explicit question/answer
# forms can additionally establish by rule that the opening is itself the answer.
# Open-ended requests stay in the broader word-verified distribution.
def direct_answer(script, text):
    ask = " ".join(speech_content(script))
    reply = " ".join(words(text))
    time_words = r"(?:[0-9]+|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|noon|midnight)"
    answer_lead = r"(?:(?:it is|it's|the time is|it is currently|it's currently) )?"
    if re.search(
        r"\b(what time is it|what's the time|what is the time|tell me the time)\b", ask
    ):
        return bool(re.match(answer_lead + time_words + r"\b", reply))
    if re.search(r"\b(what day is it|what day is today|day of the week)\b", ask):
        day = r"(monday|tuesday|wednesday|thursday|friday|saturday|sunday)"
        return bool(
            re.match(r"(?:(today is|today's|it is|it's) )?" + day + r"\b", reply)
        )
    if re.search(r"\b(what colou?r is the sky|colou?r of the sky)\b", ask):
        return bool(
            re.match(r"(?:(the sky is|it is|it's) )?(blue|gray|grey|black)\b", reply)
        )
    if ask in {"are you there", "can you hear me", "are you listening"}:
        return bool(
            re.match(r"(yes|i can hear you|i'm here|i am here|i'm listening)\b", reply)
        )
    return False


@contextmanager
def local_reader():
    venv, model = os.environ.get("ANSWER_VENV"), os.environ.get("ANSWER_MODEL")
    if not venv and not model:
        yield None
        return
    if not venv or not model:
        raise ValueError("set both ANSWER_VENV and ANSWER_MODEL or neither")
    # The word reader's environment needs neither the caller's scipy nor a network.
    command = [
        str(Path(venv) / "bin/python"),
        "-I",
        "-u",
        str(Path(__file__).with_name("kr3_decode.py")),
        model,
    ]
    with subprocess.Popen(
        command,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        env={**os.environ, "HF_HUB_OFFLINE": "1", "OMP_NUM_THREADS": "2"},
    ) as proc:
        try:
            if proc.stdout.readline() != b"ready\n":
                raise RuntimeError("word reader did not start")

            def decode(samples):
                proc.stdin.write(
                    base64.b64encode(samples.astype("<i2").tobytes()) + b"\n"
                )
                proc.stdin.flush()
                return json.loads(proc.stdout.readline())

            yield decode
        finally:
            proc.stdin.close()


def run(kit, segment, recognize):
    rows, unplayed = ledger(kit, segment)
    folder = kit / segment
    if not folder.is_dir():
        raise ValueError("segment folder missing")
    groups = bus_by_play(folder, rows)
    reasons = Counter()
    counts = Counter()
    cohorts = Counter()
    values = defaultdict(list)
    question_receipts = Counter()
    # A declared stream with no messages can occur on the found build.
    for stream_topic, child in (
        ("mic1/audio", "audio1/mic1_audio.jsonl"),
        ("mic2/audio", "audio/mic2_audio.jsonl"),
    ):
        counts[stream_topic] = 0
        if (folder / child).is_file():
            first_records = records(folder / child, stream_topic)
            try:
                counts[stream_topic] = int(next(first_records, None) is not None)
            finally:
                first_records.close()
    room = bool(counts["mic1/audio"])
    topic, child = (
        ("mic1/audio", "audio1/mic1_audio.jsonl")
        if room
        else ("mic2/audio", "audio/mic2_audio.jsonl")
    )
    candidates = []
    for i, (row, group) in enumerate(zip(rows, groups)):
        cohort = row["cohort"]
        cohorts[cohort] += 1
        if cohort != "question":
            continue
        receipt = question_receipt(group, row["script"])
        question_receipts[receipt] += 1
        reason, anchor = attribution(group)
        counts["admitted"] += int(
            any(e["verdict"] == "answered" for h, e in group["voice/turn"])
        )
        counts["answer_packet"] += int(
            any(
                e.get("first_answer_audio_ms") is not None
                for h, e in group["voice/exchange"]
            )
        )
        if not row["whole"] or not row["clear"]:
            reason = "partial_or_busy_play"
        elif row["person_detected"]:
            reason = "occupied_play"
        if reason:
            reasons[reason] += 1
            continue
        exchange = anchor[2]
        for label, first, last in (
            ("end_to_words_ms", None, "words_ms"),
            ("words_to_first_chat_piece_ms", "words_ms", "chat_first_ms"),
            ("first_chat_piece_to_audio_ms", "chat_first_ms", "first_answer_audio_ms"),
        ):
            before = 0 if first is None else exchange.get(first)
            after = exchange.get(last)
            if before is not None and after is not None and after >= before:
                values[label].append(after - before)
        if not counts[topic]:
            reasons["missing_audio"] += 1
            continue
        start = row["start"] - 650_000
        end = min(start + 24_900_000, row["end"] + 16_000_000)
        if i + 1 < len(rows):
            end = min(end, rows[i + 1]["start"] - 650_000)
        candidates.append((row, anchor, (start, end), receipt))
    if candidates:
        audio = audio_windows(
            folder / child, (r[2] for r in candidates), topic, wall=True
        )
        for (row, (stamp, texts, exchange, has_schedule), _, receipt), (
            reason,
            origin,
            pcm,
        ) in zip(candidates, audio, strict=True):
            if reason:
                reasons[reason] += 1
                continue
            ref = kit / "clips" / (row["id"] + ".wav")
            if not ref.is_file():
                reasons["missing_reference"] += 1
                continue
            result = score_audio(
                pcm,
                origin,
                ref,
                stamp,
                recognize,
                lambda heard, expected=texts: answer_prefix(heard, expected),
            )
            if "onset_ms" in result:
                values["acoustic_candidate_ms"].append(result["onset_ms"])
            reason = result["reason"]
            if reason == "measured" and not room:
                reason = "mic2_diagnostic"
            if reason == "measured":
                values["word_verified_ms"].append(result["latency_ms"])
                if receipt != "complete_question":
                    reason = receipt
            if reason == "measured":
                values["spoken_reply_ms"].append(result["latency_ms"])
                if direct_answer(row["script"], texts[0]):
                    values["direct_answer_ms"].append(result["latency_ms"])
                if has_schedule:
                    values["playout_to_word_ms"].append(result["playout_to_word_ms"])
                counts["negative_gap"] += int(result["latency_ms"] < 0)
            reasons[reason] += 1
    return {
        "played": len(rows),
        "unplayed": unplayed,
        "cohorts": dict(cohorts),
        "coverage": dict(counts),
        "offline_reader": int(recognize is not None),
        "question_receipts": dict(question_receipts),
        "reasons": dict(reasons),
        "metrics": {
            key: {
                "n": len(values[key]),
                "p50": number_pair(values[key])[0],
                "p90": number_pair(values[key])[1],
            }
            for key in (
                "acoustic_candidate_ms",
                "word_verified_ms",
                "direct_answer_ms",
                "spoken_reply_ms",
                "playout_to_word_ms",
                "end_to_words_ms",
                "words_to_first_chat_piece_ms",
                "first_chat_piece_to_audio_ms",
            )
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kit", type=Path)
    parser.add_argument("segment", choices=["s0", "c"])
    args = parser.parse_args()
    with local_reader() as reader:
        print(json.dumps(run(args.kit, args.segment, reader), sort_keys=True))
