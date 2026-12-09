"""Dry run of Friday's scorer on a real pulled recording (offline, numbers only).

A pulled folder holds one boot's `bus/` (voice_turn, voice_timing, voice_playout,
voice_exchange, voice_said) and `audio1/mic1_audio.jsonl`, for many plays. Its
merge's `*-endpoints.tsv` gives each play's clip and its start and end on the
lamp's clock. Every frozen Friday attempt whose clip was played is given that
play's window: its segment links the same `bus/` and `audio1/`, with
`lamp_minus_mac_ns` 0, as the play times are already the lamp's. The ledger
carries the play's own end-of-turn wait. Attempts whose clip was not played stay
`not_reached`.

Each clip was played once, so a clip's three arms share one play. Per-arm
results are then the same reply read three times, and paired differences are 0
by construction. This checks the plumbing end to end (ledger, segments, reader,
report), not the arms.

`friday_cases.report` and `friday_report.render` run unchanged. With
`--model`, `friday_words.report` runs too, in its arm64 reader environment.
The output is the counts and the report's post: numbers and codes, no words.
"""

import argparse
import csv
import json
import sys
import tempfile
from collections import Counter
from pathlib import Path

BASE = Path(__file__).resolve().parent
sys.path.insert(0, str(BASE))
import friday_cases  # noqa: E402
import friday_report  # noqa: E402

ORDER = BASE / "friday-three-order.json"


def plays_of(endpoints):
    """clip -> (start_ns, end_ns, end-of-turn waits) from a merge's endpoints TSV."""
    out = {}
    rows = csv.DictReader((s for s in endpoints if not s.startswith("#")), delimiter="\t")
    for r in rows:
        clip = r["id"]
        start, end = round(float(r["play_start_lamp"]) * 1e9), round(float(r["play_end_lamp"]) * 1e9)
        got = out.setdefault(clip, dict(start=start, end=end, waits=[]))
        if (got["start"], got["end"]) != (start, end):
            raise ValueError(f"clip {clip} played more than once")
        if r["flag"] == "match" and r["includes_silence_wait_ms"].isdigit():
            got["waits"].append(int(r["includes_silence_wait_ms"]))
    return out


def build(pulled, endpoints, run):
    for part in ("bus", "audio1"):
        if not (pulled / part).is_dir():
            raise ValueError(f"pulled folder lacks {part}/")
    plays = plays_of(endpoints)
    order = json.loads(ORDER.read_bytes())
    ledger, played = [], Counter()
    for c in order:
        p = plays.get(c["clip"])
        if p is None:
            ledger.append(dict(c, played=False, reason="not_reached"))
            continue
        seg = run / "segments" / f"{c['attempt']:03d}"
        seg.mkdir(parents=True)
        for part in ("bus", "audio1"):
            (seg / part).symlink_to((pulled / part).resolve(), target_is_directory=True)
        (seg / "lamp_minus_mac_ns").write_text("0\n")
        ledger.append(dict(c, played=True, reason=None, play_start_ns=p["start"], play_end_ns=p["end"],
                           endpoint_quiet_ms=p["waits"] or None, chat_requests=None, routes=None,
                           chat_usage=None))
        played[c["arm"]] += 1
    (run / "ledger.jsonl").write_text("".join(json.dumps(r) + "\n" for r in ledger))
    summary = dict(outcome="dry run", product="no lamp", played={a: played[a] for a in friday_report.ARMS},
                   near_route=[])
    (run / "summary.json").write_text(json.dumps(summary))
    return summary, ledger


def dry_run(pulled, endpoints_path, model=None):
    with tempfile.TemporaryDirectory() as tmp:
        run = Path(tmp) / "run"
        run.mkdir()
        with endpoints_path.open() as e:
            summary, ledger = build(pulled, e, run)
        cases = friday_cases.report(run, BASE)
        words = None
        if model is not None:
            import friday_words
            from independent_word import Reader
            words = friday_words.report(run, BASE, Reader(model))
        post = friday_report.render(summary, ledger, cases, words, None)
    arms = {a: {k: v for k, v in cases["arms"][a].items()} for a in friday_report.ARMS}
    return dict(scheduled=len(ledger), played=summary["played"], arms=arms,
                bases=dict(Counter(r.get("basis") for r in cases["rows"])),
                post_first_line=post.splitlines()[0])


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("pulled", type=Path, help="pulled folder with bus/ and audio1/")
    p.add_argument("endpoints", type=Path, help="the merge's endpoints TSV for that folder")
    p.add_argument("--model", type=Path, help="local Vosk model, to run friday_words too")
    a = p.parse_args()
    print(json.dumps(dry_run(a.pulled, a.endpoints, a.model), separators=(",", ":"), allow_nan=False))
