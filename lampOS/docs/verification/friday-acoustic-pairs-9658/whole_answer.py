"""Check complete emitted text locally for strict, room-timed Friday questions."""

import argparse
from collections import Counter
from datetime import datetime
import hashlib
import json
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


def audit(score, kit, raw_room, zone):
    room = json.loads(raw_room)
    plays, unplayed = score.ledger(kit, "s0")
    if (room["scorer"], room["segment"], room["played"], room["unplayed"]) != (
        "5657c4f81",
        "s0",
        len(plays),
        unplayed,
    ):
        raise ValueError("room and play ledger disagree")
    if zone is not None:
        ZoneInfo(zone)
    groups = {
        p["n"]: (p, g)
        for p, g in zip(plays, score.bus_by_play(kit / "s0", plays), strict=True)
    }
    rows, seen = [], set()
    for row in room["answered"]:
        key = row["boot"], row["verdict_seq"]
        if key in seen:
            raise ValueError("duplicate acoustic verdict")
        seen.add(key)
        if (row["reason"], row.get("cohort"), row.get("receipt")) != (
            "measured",
            "question",
            "complete_question",
        ) or row.get("direct") is not True:
            continue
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
