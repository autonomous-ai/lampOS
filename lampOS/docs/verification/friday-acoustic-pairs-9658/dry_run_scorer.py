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
import whole_answer  # noqa: E402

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


def batched(plays):
    """`whole_answer.native_groups`, unchanged, called once per bus folder and
    topic set with every play of the recording, and each case served its own
    play from that one pass. A pulled recording holds hours of records; read
    whole for each of the order's 159 attempts it outruns any time limit. A
    play's records end at the next play's start, as a case's segment does on
    Friday."""
    real = whole_answer.native_groups
    cache = {}

    def native_groups(folder, asked, topics=whole_answer.TOPICS):
        key = (str((folder / "bus").resolve()), tuple(topics))
        if key not in cache:
            every = sorted(plays, key=lambda p: (p["start"], p["end"]))
            groups, totals = real(folder, every, topics)
            cache[key] = ({(p["start"], p["end"]): g for p, g in zip(every, groups)}, totals)
        by_play, totals = cache[key]
        return [by_play[(p["start"], p["end"])] for p in asked], totals

    return native_groups


def plays_for(ledger):
    """The play windows the readers make of the ledger's played attempts
    (`lamp_minus_mac_ns` 0), one per play."""
    seen = {}
    for r in ledger:
        if r.get("played"):
            start, end = r["play_start_ns"], r["play_end_ns"]
            seen[(start, end)] = dict(n=r["attempt"], clip=r["clip"], mac_start=start, mac_end=end,
                                      offset=0, start=start // 1000, end=end // 1000, whole=True)
    return list(seen.values())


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


def dry_run(pulled, endpoints_path, model=None, words_clips=5):
    with tempfile.TemporaryDirectory() as tmp:
        run = Path(tmp) / "run"
        run.mkdir()
        with endpoints_path.open() as e:
            summary, ledger = build(pulled, e, run)
        friday_cases.native_groups = batched(plays_for(ledger))
        cases = friday_cases.report(run, BASE)
        words = None
        if model is not None:
            # The first-word reader reads the mic's sound for each case: on a
            # recording of hours that is the whole file each time, so this
            # checks it on `words_clips` clips, one case each.
            import friday_words
            from independent_word import Reader
            words_run = Path(tmp) / "words"
            words_run.mkdir()
            with endpoints_path.open() as e:
                _, words_ledger = build(pulled, e, words_run)
            # Clips the case reader timed (a whole question, answered, no cue):
            # on a continuous playlist the rest overlap the next play or carry
            # more than one verdict, which says nothing of the word reader.
            timed = {r["clip"] for r in cases["rows"] if r.get("last_voiced_to_answer_start_ms") is not None}
            kept, taken = set(), []
            for r in words_ledger:
                if r.get("played") and r["clip"] in timed and r["clip"] not in kept and len(kept) < words_clips:
                    kept.add(r["clip"])
                    taken.append(r["attempt"])
            for r in words_ledger:
                if r.get("played") and r["attempt"] not in taken:
                    r.update(played=False, reason="not_reached")
            (words_run / "ledger.jsonl").write_text("".join(json.dumps(r) + "\n" for r in words_ledger))
            friday_words.native_groups = batched(plays_for(words_ledger))
            words = friday_words.report(words_run, BASE, Reader(model))
        post = friday_report.render(summary, ledger, cases, words, None)
    arms = {a: {k: v for k, v in cases["arms"][a].items()} for a in friday_report.ARMS}
    return dict(scheduled=len(ledger), played=summary["played"], arms=arms,
                words=None if words is None else {a: words["arms"][a] for a in friday_report.ARMS},
                bases=dict(Counter(r.get("basis") for r in cases["rows"])),
                post_first_line=post.splitlines()[0])


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("pulled", type=Path, help="pulled folder with bus/ and audio1/")
    p.add_argument("endpoints", type=Path, help="the merge's endpoints TSV for that folder")
    p.add_argument("--model", type=Path, help="local Vosk model, to run friday_words too")
    p.add_argument("--words-clips", type=int, default=5, help="clips the first-word reader is run on (default 5)")
    a = p.parse_args()
    print(json.dumps(dry_run(a.pulled, a.endpoints, a.model, a.words_clips), separators=(",", ":"), allow_nan=False))
