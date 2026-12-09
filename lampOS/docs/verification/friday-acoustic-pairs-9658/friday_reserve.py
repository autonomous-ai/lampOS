"""Check the 74 original dispositions and score the predeclared candidate-only reserve."""
import argparse
import csv
from datetime import datetime
from hashlib import sha256
from itertools import groupby
import json
from pathlib import Path
import re
import sys
from zoneinfo import ZoneInfo

sys.path.insert(0, str(Path(__file__).resolve().parent))
from friday_event_times import arm_summary, measure_blocks, primary_order
from whole_answer import number, strict_json

BASE = Path(__file__).resolve().parent
RESERVE_SHA = "b066f1385feb95b20a62c2b4894f1a62731dad0f382d921a1fef613f0bb36593"
ZONE = ZoneInfo("Asia/Ho_Chi_Minh")
OPEN, LAST_START, FREE = (
    int(datetime(2026, 12, 11, h, m, tzinfo=ZONE).timestamp()) * 10**9
    for h, m in [(5, 0), (7, 45), (8, 0)]
)


def reserve_order():
    raw = (BASE / "friday-reserve-proposal.json").read_bytes()
    if sha256(raw).hexdigest() != RESERVE_SHA:
        raise ValueError("wrong reserve order")
    return [dict(attempt=74 + r["reserve"], block=5, arm="on",
                 s0_play=r["bank_play"], clip=r["clip"]) for r in json.loads(raw)]


def read_tsv(path, required):
    with path.open(newline="") as stream:
        rows = csv.DictReader(stream, delimiter="\t")
        fields = rows.fieldnames or []
        if len(set(fields)) != len(fields) or not set(required).issubset(fields):
            raise ValueError("invalid player ledger header")
        return list(rows)


def block_disposition(kit, planned):
    playlist = read_tsv(kit / "live-playlist.tsv", ("n", "id"))
    expected = [(str(i), row["clip"]) for i, row in enumerate(planned, 1)]
    if [(r["n"], r["id"]) for r in playlist] != expected:
        raise ValueError("block playlist differs from frozen order")
    plays = read_tsv(kit / "plays-s0.tsv", ("n", "id", "ended", "start_ns", "end_ns"))
    skipped = read_tsv(kit / "not-played-s0.tsv", ("n", "id", "why"))
    terminal = (kit / "receipt-s0.txt").read_text().splitlines()
    started = [line[8:] for line in terminal if line.startswith("started=")]
    ended = [line for line in terminal if line.startswith("ended=")]
    counts = [line for line in terminal if line.startswith("not_played=")]
    if len(ended) != 1 or len(counts) != 1 or len(started) != 1:
        raise ValueError("player did not leave a unique terminal receipt")
    match = re.fullmatch(r"ended=(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d) (.+)", ended[0])
    if not match:
        raise ValueError("invalid player terminal receipt")
    clock_format = "%Y-%m-%d %H:%M:%S"
    began = datetime.strptime(started[0], clock_format + " %z")
    ended = datetime.strptime(match[1], clock_format).replace(tzinfo=began.tzinfo)
    begin_ns, end_ns = (int(t.timestamp()) * 10**9 for t in (began, ended))
    if not OPEN <= begin_ns <= end_ns <= FREE:
        raise ValueError("terminal clock outside Friday booking or before start")
    why = match[2]
    if not (why in {"done", "interrupted", "paused"} or why.startswith(("end_by ", "stopped: "))):
        raise ValueError("unknown player terminal reason")
    expected_count = f"not_played={len(skipped)}" + (f" ({why})" if skipped else "")
    if (counts[0] != expected_count or any(r["why"] != why for r in skipped)
            or (why == "done" and skipped)):
        raise ValueError("player skip count or reason mismatch")
    keys = [(r["n"], r["id"]) for r in plays + skipped]
    stopped = [i for i,r in enumerate(plays) if r["ended"] == "stopped"]
    if (keys != expected or any(r["ended"] not in ("whole", "stopped") for r in plays)
            or (stopped and (stopped != [len(plays)-1] or not why.startswith("stopped: ")))
            or (why == "done" and not plays)):
        raise ValueError("incomplete, duplicated or reordered player dispositions")
    intervals = [(int(r["start_ns"]), int(r["end_ns"])) for r in plays]
    if any(not OPEN <= start <= LAST_START or not start < end <= FREE for start, end in intervals):
        raise ValueError("play outside Friday booking")
    # Both receipt times are truncated to seconds by the player. Only a
    # strictly later second proves the following independent block started later.
    finish_upper = end_ns + 10**9
    if any(start < begin_ns or end >= finish_upper for start,end in intervals):
        raise ValueError("played interval outside player start or terminal clock")
    return intervals, {planned[int(r["n"]) - 1]["attempt"] for r in skipped}, begin_ns, finish_upper


def evaluate(blocks, reserve=None):
    primary = primary_order()
    groups = [list(g) for _, g in groupby(primary, key=lambda r: (r["block"], r["arm"]))]
    if len(blocks) != len(groups):
        raise ValueError("all eight original block dispositions are required")
    extra = reserve_order()
    plan = primary + (extra if reserve else [])
    if reserve:
        blocks = [*blocks, reserve]
        groups.append(extra)
    previous_end = OPEN - 1
    previous_finish_upper = OPEN
    unplayed = set()
    for (kit, receipt_path), group in zip(blocks, groups, strict=True):
        intervals, skipped, begin_ns, finish_upper = block_disposition(kit, group)
        if begin_ns < previous_finish_upper:
            raise ValueError("player receipts overlap or order is unresolved at second precision")
        previous_finish_upper = finish_upper
        receipt = strict_json(receipt_path.read_bytes())
        expected = {
            (local, r["attempt"], r["clip"])
            for local, r in enumerate(group, 1) if r["attempt"] not in skipped
        }
        actual = [
            (number(r["local_play"]), number(r["attempt"]), r["clip"]) for r in receipt["plays"]
        ]
        if len(actual) != len(expected) or set(actual) != expected:
            raise ValueError("receipt attempts disagree with this recording's frozen block")
        for start, end in intervals:
            if start <= previous_end:
                raise ValueError("recordings overlap or are out of schedule order")
            previous_end = end
        unplayed.update(skipped)
    report = measure_blocks(blocks, plan)
    rows = report["attempts"]
    if {r["attempt"] for r in rows if r["status"] == "unplayed"} != unplayed:
        raise ValueError("event report and player dispositions disagree")
    for row in rows:
        if row["attempt"] in unplayed:
            row["status"] = "not_played"
    primary_arms = arm_summary(rows[:74])
    trigger = primary_arms["on"]["event"]["timed"] < 30
    if reserve and not trigger:
        raise ValueError("original candidate already reached 30")
    if reserve and not all(r["eligible"] for r in rows[74:]):
        raise ValueError("reserve includes an ineligible question")
    report.update(primary_arms=primary_arms, reserve_triggered_by_count=trigger,
                  reserve_supplied=reserve is not None, reserve_arm=arm_summary(rows[74:])["on"])
    return report


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--block", type=Path, nargs=2, action="append", metavar=("KIT", "RECEIPT"))
    p.add_argument("--reserve", type=Path, nargs=2, metavar=("KIT", "RECEIPT"))
    p.add_argument("--print-reserve-order", action="store_true")
    a = p.parse_args()
    if a.print_reserve_order and (a.block or a.reserve):
        p.error("choose the order or the report")
    result = reserve_order() if a.print_reserve_order else evaluate(a.block or [], a.reserve)
    print(json.dumps(result, separators=(",", ":"), allow_nan=False))
