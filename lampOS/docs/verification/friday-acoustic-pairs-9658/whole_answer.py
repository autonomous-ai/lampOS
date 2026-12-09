"""Check complete emitted text locally for strict, room-timed Friday questions."""

import argparse
import base64
from bisect import bisect_right
from collections import Counter, defaultdict
from datetime import datetime
import hashlib
import json
import math
from pathlib import Path
import re
import sys
from zoneinfo import ZoneInfo

SCORER = "96838866cf348f09f0049c5e79b2db42adda4cffc9b039a0cc72e19417a4dad0"
WEEK = "monday tuesday wednesday thursday friday saturday sunday".split()
SMALL = "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen".split()
TENS = "twenty thirty forty fifty sixty seventy eighty ninety".split()


def spell(n):
    if n < 20:
        return SMALL[n]
    return TENS[n // 10 - 2] + (" " + SMALL[n % 10] if n % 10 else "")


def clock_forms(hour, minute):
    h = hour % 12 or 12
    mins = {str(minute), spell(minute)}
    if minute < 10:
        mins |= {f"{minute:02d}", "oh " + spell(minute)}
    readings = {f"{h}:{minute:02d}"} | {
        f"{a} {b}" for a in (str(h), spell(h)) for b in mins
    }
    suffix = "am" if hour < 12 else "pm"
    return readings | {s + " " + suffix for s in readings}


def check(form, raw, *, start_ms=None, heard_ms=None, zone=None):
    # Only fold ordinary spacing, case and a single terminal period/exclamation.
    # A slash, sign, question mark, correction or second sentence remains significant.
    text = " ".join(raw.lower().replace("’", "'").strip().split())
    if text.endswith((".", "!")):
        text = text[:-1]
    if not re.fullmatch(r"[a-z0-9': ]+", text):
        return "unresolved"
    if form in ("time", "weekday"):
        if zone is None or start_ms is None or heard_ms is None or start_ms > heard_ms:
            return "unresolved"
        tz = ZoneInfo(zone)
        # Cover the entire question through the heard onset, plus wall-clock rounding.
        start, end = (start_ms - 1) / 1000, (heard_ms + 1) / 1000
        begin = datetime.fromtimestamp(start, tz)
        if form == "weekday":
            if begin.date() != datetime.fromtimestamp(end, tz).date():
                return "unresolved"
            value = re.sub(r"^(?:today is|today's|it is|it's) ", "", text)
            if value in WEEK:
                return "expected" if WEEK[begin.weekday()] == value else "contradicted"
        elif int(start // 60) == int(end // 60):
            value = re.sub(r"^(?:the time is|it is|it's|currently) ", "", text)
            if value in clock_forms(begin.hour, begin.minute):
                return "expected"
            if any(value in clock_forms(h, m) for h in range(24) for m in range(60)):
                return "contradicted"
        return "unresolved"
    if form == "weight":
        m = re.fullmatch(
            r"(?:(?:there are|one pound is|a pound contains|a pound has) )?([a-z0-9]+)(?: (ounces?|oz|pounds?|grams?|kilograms?))?(?: in (?:a|one) pound)?",
            text,
        )
        if m and (m[1].isdecimal() or m[1] in SMALL + TENS):
            sixteen = m[1] == "sixteen" or m[1].lstrip("0") == "16"
            if sixteen and m[2] in (None, "ounces", "ounce", "oz"):
                return "expected"
            # Alternative units can express equivalent weights, so leave them open.
            if m[2] in ("ounces", "ounce", "oz", None) or (
                sixteen and m[2] in ("pounds", "grams", "kilograms")
            ):
                return "contradicted"
    if form in ("addition", "percent"):
        equation, digit, word = (
            ("two plus two", "4", "four")
            if form == "addition"
            else ("fifteen percent of eighty", "12", "twelve")
        )
        m = re.fullmatch(
            rf"(?:(?:the answer is|{equation} (?:is|equals)|it is|it's) )?([a-z0-9]+)",
            text,
        )
        if m and (m[1].isdecimal() or m[1] in SMALL + TENS):
            return (
                "expected"
                if m[1] in (digit, word)
                or (m[1].isdecimal() and m[1].lstrip("0") == digit)
                else "contradicted"
            )
    patterns = {
        "capital": r"(?:(?:the capital of australia is|australia's capital is|it's|it is) )?canberra",
        "spelling": r"(?:necessary is spelled )?n e c e s s a r y",
        "spanish": r"(?:thank you in spanish is |you say )?gracias",
        "greeting": r"(?:good )?morning",
    }
    if form in patterns and re.fullmatch(patterns[form], text):
        return "expected"
    return "unresolved"


# Recorder declarations for the six native sources consumed by attribution on 18572.
# The timing publisher is latest-value, so its sequence can skip without an event loss.
TOPICS = {
    "voice/heard": ("lamp_msgs/Speech", "event"),
    "voice/said": ("lamp_msgs/Speech", "event"),
    "voice/turn": ("lamp_msgs/VoiceTurn", "event"),
    "voice/exchange": ("lamp_msgs/VoiceExchange", "event"),
    "voice/timing": ("lamp_msgs/VoiceTiming", "latest"),
    "voice/playout": ("lamp_msgs/VoicePlayout", "event"),
}
CADENCE = {
    "voice/timing": {"period_ms": 100, "lifespan_ms": 500},
    "voice/playout": {"period_ms": 20, "lifespan_ms": 200},
}


def strict_json(raw):
    def unique(pairs):
        obj = dict(pairs)
        if len(obj) != len(pairs):
            raise ValueError("duplicate JSON key in source evidence")
        return obj

    def finite(token):
        value = float(token)
        if not math.isfinite(value):
            raise ValueError("nonfinite number in source evidence")
        return value

    return json.loads(
        raw, object_pairs_hook=unique, parse_constant=finite, parse_float=finite
    )


def number(value):
    if type(value) is not int or not 0 <= value < 2**64:
        raise ValueError("invalid unsigned integer in source evidence")
    return value


def ident(value):
    if (
        not isinstance(value, str)
        or not 0 < len(value.encode()) <= 128
        or not value.isprintable()
    ):
        raise ValueError("invalid session or clock identifier")


def check_payload(topic, body):
    if not isinstance(body, dict):
        raise ValueError("invalid native message")
    if topic in ("voice/heard", "voice/said"):
        if body.get("request") is not None:
            number(body["request"])
        if (
            not isinstance(body.get("text"), str)
            or type(body.get("finished")) is not bool
            or (body.get("locale") is not None and not isinstance(body["locale"], str))
        ):
            raise ValueError("invalid Speech message")
        return
    number(body["request"])
    if topic == "voice/turn":
        if body["verdict"] not in ("answered", "held_back"):
            raise ValueError("invalid turn verdict")
    elif topic == "voice/exchange":
        for field in ("words_ms", "cue_ms", "chat_first_ms", "first_answer_audio_ms"):
            if body.get(field) is not None:
                number(body[field])
        calls = body.get("calls", [])
        if (
            not isinstance(calls, list)
            or len(calls) > 16
            or any(
                not isinstance(c, dict)
                or not isinstance(c.get("name"), str)
                or not re.fullmatch("[a-z0-9_]{1,40}", c["name"])
                for c in calls
            )
        ):
            raise ValueError("invalid exchange calls")
        words = [body.get("sent"), body.get("reply")]
        for call in calls:
            words.extend((call.get("args"), call.get("result")))
        for item in words:
            if item is not None and (
                not isinstance(item, dict)
                or not isinstance(item.get("text"), str)
                or len(item["text"].encode()) > 2048
                or type(item.get("cut", False)) is not bool
            ):
                raise ValueError("invalid exchange word field")
    else:
        ident(body["session_id"])
        number(body["turn"])
        stamp = body["stamp"]
        ident(stamp["clock_id"])
        now = number(stamp["at_us"])
        number(stamp["sequence"])
        if topic == "voice/playout":
            start, end = number(body["start_us"]), number(body["end_us"])
            if (
                not 0 < end - start <= 200_000
                or start > now + 2_000_000
                or type(body["level"]) not in (int, float)
                or not 0 <= body["level"] <= 1
            ):
                raise ValueError("invalid playout interval")
        else:
            event, state = body["event"], body["state"]
            if (
                event
                not in ("state", "scheduled", "finished", "interrupted", "cancelled")
                or state not in ("resting", "listening", "thinking", "speaking")
                or type(body.get("accepting_input")) is not bool
            ):
                raise ValueError("invalid voice timing event")
            if event == "scheduled":
                if (
                    state != "thinking"
                    or not now <= number(body["first_audio_us"]) <= now + 2_000_000
                ):
                    raise ValueError("invalid scheduled audio timing")
            elif body.get("first_audio_us") is not None:
                raise ValueError("audio schedule on a non-scheduled event")
            if (
                event == "interrupted"
                and state != "listening"
                or event in ("finished", "cancelled")
                and state not in ("resting", "listening")
            ):
                raise ValueError("invalid terminal timing state")


def native_groups(folder, plays):
    starts = [p["start"] for p in plays]
    groups = [defaultdict(list) for _ in plays]
    totals = defaultdict(Counter)
    for topic, (kind_name, kind) in TOPICS.items():
        path = folder / "bus" / (topic.replace("/", "_") + ".jsonl")
        if not path.is_file():
            raise ValueError("missing native voice topic")
        declaration = {
            "type": kind_name,
            "version": 1,
            "kind": kind,
            **CADENCE.get(topic, {}),
        }
        declared = False
        previous = None
        last_finished = None
        seen = set()
        with path.open("rb") as stream:
            for line in stream:
                record = strict_json(line)
                if "declaration" in record:
                    d = record["declaration"]
                    if (
                        set(record) != {"topic", "declaration"}
                        or record["topic"] != topic
                        or d != declaration
                        or any(
                            type(d[k]) is not type(v) for k, v in declaration.items()
                        )
                    ):
                        raise ValueError("unexpected recorder declaration")
                    declared = True
                    continue
                if not declared or set(record) != {"header", "payload_b64"}:
                    raise ValueError("missing declaration or invalid recorder envelope")
                h = record["header"]
                if (
                    (h["topic"], h["type"], h["kind"], h["source"], h["enc"])
                    != (topic, kind_name, kind, "voice", "json")
                    or not isinstance(h["boot"], str)
                    or not re.fullmatch("[a-f0-9]{16}", h["boot"])
                ):
                    raise ValueError("unexpected recorder header")
                key = h["boot"], number(h["seq"])
                wall = number(h["at_unix_ms"]) * 1000
                at = number(h["at_us"])
                if key[1] == 0 or key in seen:
                    raise ValueError("duplicate or invalid publisher sequence")
                seen.add(key)
                body = strict_json(
                    base64.b64decode(record["payload_b64"], validate=True)
                )
                check_payload(topic, body)
                i = bisect_right(starts, wall) - 1
                if previous is not None:
                    old, boot, seq, old_wall, old_at = previous
                    if wall < old_wall or (
                        boot == key[0] and (at < old_at or key[1] <= seq)
                    ):
                        raise ValueError("out-of-order native records")
                    if boot != key[0] or (kind != "latest" and key[1] != seq + 1):
                        for affected in range(max(0, old), i + 1):
                            groups[affected]["incomplete"].append(topic)
                previous = i, *key, wall, at
                if topic == "voice/timing":
                    # Once a turn ends, ExpressionOut repeats its terminal status at rest.
                    # Keep the first edge. Only adjacent matching Finished heartbeats may
                    # carry across play windows without becoming a second turn event.
                    stamp = body["stamp"]
                    terminal = None
                    if (
                        body["event"] == "finished"
                        and body["state"] == "resting"
                        and stamp["at_us"] == at
                        and h.get("clock") in (None, stamp["clock_id"])
                    ):
                        terminal = (
                            key[0],
                            body["request"],
                            body["turn"],
                            body["session_id"],
                            stamp["clock_id"],
                            body["accepting_input"],
                        )
                    repeat = (
                        terminal is not None
                        and last_finished is not None
                        and last_finished[0] == terminal
                        and key[1] == last_finished[1] + 1
                        and stamp["sequence"] == last_finished[2] + 1
                        and 0 < at - last_finished[3] <= 500_000
                    )
                    last_finished = (
                        (terminal, key[1], stamp["sequence"], at) if terminal else None
                    )
                    if repeat or body["event"] == "state":
                        continue
                if body.get("request") is not None:
                    totals[topic][body["request"]] += 1
                if i < 0 or wall > plays[i]["end"] + 25_000_000:
                    continue
                groups[i][topic].append((h, body))
        if not declared:
            raise ValueError("missing recorder declaration")
    return groups, totals


def audit(score, kit, raw_room, zone):
    room = strict_json(raw_room)
    plays, unplayed = score.ledger(kit, "s0")
    if (
        room["scorer"],
        room["segment"],
        number(room["played"]),
        number(room["unplayed"]),
    ) != (
        "5657c4f81",
        "s0",
        len(plays),
        unplayed,
    ):
        raise ValueError("room and play ledger disagree")
    if zone is not None:
        ZoneInfo(zone)
    native, totals = native_groups(kit / "s0", plays)
    groups = {p["n"]: (p, g) for p, g in zip(plays, native, strict=True)}
    rows, seen = [], set()
    for row in room["answered"]:
        key = row["boot"], number(row["verdict_seq"])
        number(row["request"])
        if row.get("play") is not None:
            number(row["play"])
        if key in seen:
            raise ValueError("duplicate acoustic verdict")
        seen.add(key)
        if (row["reason"], row.get("cohort"), row.get("receipt")) != (
            "measured",
            "question",
            "complete_question",
        ) or row.get("direct") is not True:
            continue
        number(row["room_first_answer_us"])
        ident(row["session"])
        play, group = groups[row["play"]]
        if (
            play["id"],
            play["cohort"],
            play["whole"],
            play["clear"],
            play["person_detected"],
        ) != (row["clip"], "question", True, True, False):
            raise ValueError("played question differs from room ledger")
        reason, observation = score.attribution(group)
        if (
            reason
            or score.question_receipt(group, play["script"]) != "complete_question"
        ):
            raise ValueError("incomplete attribution or question")
        header, verdict = group["voice/turn"][0]
        if (
            header["boot"],
            header["seq"],
            verdict["request"],
            group["voice/playout"][0][1]["session_id"],
        ) != (*key, row["request"], row["session"]):
            raise ValueError("room and bus identity disagree")
        # Publisher boots differ across topics on the lamp. Each topic must be stable.
        for topic, events in group.items():
            if topic.startswith("voice/") and len({h["boot"] for h, _ in events}) > 1:
                raise ValueError("publisher restarted within a topic")
        req = row["request"]
        for topic in TOPICS:
            if totals[topic][req] != sum(
                b.get("request") == req for _, b in group[topic]
            ):
                raise ValueError("request evidence spans multiple play windows")
        playout = group["voice/playout"][0][1]
        timing_id = playout["stamp"]["clock_id"], playout["session_id"], playout["turn"]
        for topic in ("voice/timing", "voice/playout"):
            if any(
                (b["stamp"]["clock_id"], b["session_id"], b["turn"]) != timing_id
                for _, b in group[topic]
                if b["request"] == req
            ):
                raise ValueError("mixed timing or playout identity")
        said = [v for _, v in group["voice/said"] if v.get("request") == row["request"]]
        if (
            not said
            or said[-1].get("finished") is not True
            or any(v.get("finished") is not False for v in said[:-1])
        ):
            raise ValueError("expected exactly one completed emitted answer")
        _, texts, _, _ = observation
        if len(texts) != 1 or not score.direct_answer(play["script"], texts[0]):
            raise ValueError("direct opening differs from room ledger")
        form, _ = score.script_form(play["script"])
        tz = (
            "Europe/London"
            if form == "time" and "london" in score.speech_content(play["script"])
            else zone
        )
        heard_ms = (
            header["at_unix_ms"]
            + (row["room_first_answer_us"] - header["at_us"]) / 1000
        )
        value = check(
            form, texts[0], start_ms=play["start"] / 1000, heard_ms=heard_ms, zone=tz
        )
        rows.append(
            dict(
                boot=key[0],
                verdict_seq=key[1],
                play=row["play"],
                request=row["request"],
                form=form,
                whole_emitted=value,
            )
        )
    return dict(
        room_sha256=hashlib.sha256(raw_room).hexdigest(),
        strict_room_rows=len(rows),
        counts=dict(Counter(r["whole_emitted"] for r in rows)),
        rows=rows,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scorer_dir", type=Path)
    parser.add_argument("kit", type=Path)
    parser.add_argument("room", type=Path)
    parser.add_argument(
        "--lamp-zone",
        help="verified lamp IANA timezone for local time and weekday questions",
    )
    args = parser.parse_args()
    if (
        hashlib.sha256((args.scorer_dir / "score.py").read_bytes()).hexdigest()
        != SCORER
    ):
        raise SystemExit("expected scorer 5657c4f81")
    sys.path.insert(0, str(args.scorer_dir.resolve()))
    import score

    print(json.dumps(audit(score, args.kit, args.room.read_bytes(), args.lamp_zone)))
