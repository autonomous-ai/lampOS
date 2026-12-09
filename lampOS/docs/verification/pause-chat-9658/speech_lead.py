"""Keep only request identity and elapsed time from a completed, paired engine replay."""
import argparse
from collections import defaultdict
import csv
import hashlib
import io
import json
import math
from pathlib import Path
from statistics import median


def checked(path, digest):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError("unexpected " + path.name)
    return data


def by_key(rows):
    rows = list(rows)
    pairs = {(r["voice"], r["order"], r["play"]): r for r in rows}
    if len(pairs) != len(rows) or len(pairs) != 84:
        raise ValueError("incomplete or repeated test case")
    return pairs


def summary(log, baseline, event_dir, room_path):
    lines = log.read_text().splitlines()
    if sum("test result: ok. 1 passed" in line for line in lines) != 1:
        raise ValueError("replay did not finish")
    result = by_key(json.loads(line[len("END_PACKETS "):]) for line in lines if line.startswith("END_PACKETS "))
    original = by_key(map(json.loads, checked(baseline, "e334a4d689068a04f02e0d783246f0fdaa88646a646e884539823945c37e1acb").splitlines()))
    if result.keys() != original.keys():
        raise ValueError("case identity mismatch")
    table = checked(event_dir / "question-plays.tsv", "1ec7cbb7cdd406c3bae8f0dd1ed5cba26184c73141d6c11a8450be46e2a403ac")
    questions = {int(r["play"]) for r in csv.DictReader(io.StringIO(table.decode()), delimiter="\t")}
    field = json.loads(checked(room_path, "27066eb7a61a1d8366597b7bb06ad8d3c04cc0b1d9a2d63cb1e6238ca62d03cf"))
    eligible = {r["play"] for r in field["replies"] if r["play"] in questions and
                r["receipt"] == "complete_question" and r["cue_status"] == "reported_absent" and
                r["reference_to_endpoint_ms"] is not None}
    groups = defaultdict(list)
    for key, run in sorted(result.items()):
        voice, order, play = key
        if (run["spoken"], run["requests"]) != (original[key]["spoken"], original[key]["requests"]):
            raise ValueError("output or request counts changed")
        leads = run["speech_lead_us"]
        if len(leads) != 2 or any(type(n) is not int or n < 0 for n in leads):
            raise ValueError("missing or reversed service marks")
        for cohort in (["all", "eligible"] if play in eligible else ["all"]):
            for arm, lead in zip(("existing", "end_only"), leads, strict=True):
                groups[cohort, voice, order, arm].append(lead)
        yield dict(voice=voice, order=order, play=play, eligible=play in eligible, speech_lead_us=leads)
    for (cohort, voice, order, arm), values in sorted(groups.items()):
        if len(values) != (17 if cohort == "eligible" else 21):
            raise ValueError("unexpected denominator")
        ordered = sorted(values)
        yield dict(cohort=cohort, voice=voice, order=order, arm=arm, n=len(values),
                   at_least_400_ms=sum(t >= 400_000 for t in values), min_us=ordered[0],
                   p50_us=median(ordered), p90_us=ordered[math.ceil(.9 * len(ordered)) - 1])


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    for arg in ("log", "baseline", "event_dir", "room_path"):
        args.add_argument(arg, type=Path)
    for row in list(summary(**vars(args.parse_args()))):
        print(json.dumps(row, separators=(",", ":")))
