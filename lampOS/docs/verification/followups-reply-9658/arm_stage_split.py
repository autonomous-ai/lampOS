"""Where a three-arm run's reply time goes, per arm, from the voice's own records
(#9658, 12 Dec, the PM's 07:42 piece 1). Numbers only.

    python3.12 -I arm_stage_split.py RUN STAGE_RECORDS > split.json

RUN is friday_run.py's output folder (ledger.jsonl, cases/NNN-before.json): each
played case's block invocation and arm. STAGE_RECORDS is stage_records.py's output
for the run's invocations, read on the lamp after the run (one offset line, then
one JSON line per record, tagged with the invocation's first 8 characters):

    ssh <root wrapper> "python3 -I - <inv> <inv> ..." < stage_records.py > STAGE_RECORDS

Per arm, from each `answer_stages` record (offsets from the line-end decision) and
its provider clocks (monotonic µs, one chat POST only):
  line end -> final words          words_ms
  line end -> chat posted          post_poll_us - decided_at_us (negative: begun early)
  chat posted -> response headers success_headers_us - post_poll_us
  chat posted -> first words       chat_first_ms - posted
  first words -> first answer audio  first_answer_audio_ms - chat_first_ms
  line end -> first answer audio   first_answer_audio_ms
and from each `local_endpoint` record: the end-of-speech wait it includes
(includes_silence_wait_ms, else silence_ms). Records are grouped by their block's
arm, not joined to single plays, so a block's extra turns count with it.
"""

import json
import math
import sys
from collections import defaultdict
from pathlib import Path


def nearest(values, q):
    values = sorted(values)
    return values[math.ceil(q * len(values)) - 1] if values else None


def stats(values):
    return dict(n=len(values), p50=nearest(values, 0.5), p90=nearest(values, 0.9))


STAGES = (
    ("end-of-speech wait (last sound -> line end)", "wait"),
    ("line end -> final words", "words"),
    ("line end -> chat posted (negative: begun early)", "posted"),
    ("chat posted -> response headers", "headers"),
    ("chat posted -> first words", "model"),
    ("first words -> first answer audio", "speech"),
    ("line end -> first answer audio", "total"),
)


def arms_by_invocation(run):
    arms = {}
    for line in (run / "ledger.jsonl").read_text().splitlines():
        case = json.loads(line)
        if not case.get("played"):
            continue
        receipt = json.loads((run / "cases" / f"{case['attempt']:03d}-before.json").read_text())
        key = receipt["invocation"][:8]
        if arms.setdefault(key, case["arm"]) != case["arm"]:
            raise ValueError("one invocation served two arms")
    return arms


def split(run, lines):
    arms = arms_by_invocation(run)
    rows = defaultdict(lambda: defaultdict(list))
    early = defaultdict(int)
    for line in lines:
        r = json.loads(line)
        if "wall_minus_monotonic_us" in r:
            continue
        arm = arms.get(r.get("invocation"))
        if arm is None:
            continue
        got = rows[arm]
        if r.get("kind") == "local_endpoint":
            wait = r.get("includes_silence_wait_ms", r.get("silence_ms"))
            if wait is not None:
                got["wait"].append(wait)
            continue
        if r.get("kind") != "answer_stages":
            continue
        if r.get("words_ms") is not None:
            got["words"].append(r["words_ms"])
        first, audio = r.get("chat_first_ms"), r.get("first_answer_audio_ms")
        if audio is not None:
            got["total"].append(audio)
        if first is not None and audio is not None:
            got["speech"].append(audio - first)
        clocks = r.get("provider_clocks") or {}
        if clocks.get("http_posts") == 1 and clocks.get("post_poll_us") is not None \
                and r.get("decided_at_us") is not None:
            posted = (clocks["post_poll_us"] - r["decided_at_us"]) / 1000
            got["posted"].append(round(posted, 3))
            if posted < 0:
                early[arm] += 1
            if clocks.get("success_headers_us") is not None:
                got["headers"].append(round((clocks["success_headers_us"] - clocks["post_poll_us"]) / 1000, 3))
            if first is not None:
                got["model"].append(round(first - posted, 3))
    return {
        arm: dict(
            stages={name: stats(rows[arm][key]) for name, key in STAGES},
            chats_posted_before_line_end=early[arm],
        )
        for arm in sorted(rows)
    }


def markdown(result):
    arms = list(result)
    out = ["| Stage | " + " | ".join(f"{a} p50 / p90 (n)" for a in arms) + " |",
           "|---|" + "---:|" * len(arms)]
    for name, _ in STAGES:
        cells = []
        for a in arms:
            s = result[a]["stages"][name]
            cells.append("—" if s["n"] == 0 else f"{s['p50']:,.0f} / {s['p90']:,.0f} ({s['n']})")
        out.append(f"| {name} | " + " | ".join(cells) + " |")
    out.append("| chats posted before the line end (kept early) | "
               + " | ".join(str(result[a]["chats_posted_before_line_end"]) for a in arms) + " |")
    return "\n".join(out)


if __name__ == "__main__":
    run, path = Path(sys.argv[1]), Path(sys.argv[2])
    result = split(run, path.read_text().splitlines())
    print(json.dumps(result, sort_keys=True))
    print(markdown(result))
