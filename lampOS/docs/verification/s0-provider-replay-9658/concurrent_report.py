"""Summarize same-budget recognition and gated packet timings by voice and order."""

import argparse
import json
from itertools import product

from late_interim_report import HERE, lines, ranks, unique


def report(repeat=False):
    suffix = "-repeat" if repeat else ""
    raw = unique(
        lines(f"concurrent-stt{suffix}.jsonl"), ["voice", "play", "order", "arm"]
    )
    runs = unique(lines(f"concurrent-engine{suffix}.jsonl"), ["voice", "play", "order"])
    voices, orders = ("Samantha", "Daniel"), ("ascending", "descending")
    readings = unique(lines("end-readiness.jsonl"), ["voice", "play"])
    finals = unique(lines("recognized-engine.jsonl"), ["input", "play", "order"])
    plays = sorted({p for _, p in readings})
    ids = set(product(voices, plays, orders))
    if (
        len(plays) != 22
        or runs.keys() != ids
        or raw.keys() != {(*i, arm) for i in ids for arm in ("ordinary", "shared")}
    ):
        raise ValueError("missing, duplicate or unexpected case")
    labels = {}
    for name in ("recognized-quality.json", "late-interim-quality.json"):
        for j in json.loads((HERE / name).read_text()):
            k = j["request"], tuple(j["spoken"])
            if k in labels:
                raise ValueError("duplicate rating")
            ok = all(j[m]["full"] == "pass" for m in ("claude", "codex"))
            labels[k] = (
                ok,
                ok and all(j[m]["opening"] == "direct" for m in ("claude", "codex")),
            )

    output = []
    for voice, order in product(voices, orders):
        ordinary, shared, changes = [], [], []
        base_final, with_final, final_changes = [], [], []
        overlaps = dropped = reused = extra = 0
        passed = direct_fast = pass_fast = fast = 0
        dispatch_lags = []
        upgrades, downgrades = [], []
        for play in plays:
            k = voice, play, order
            off, on = raw[*k, "ordinary"], raw[*k, "shared"]
            r, src = runs[k], readings[voice, play]
            if (
                off["end_ms"] != src["end_ms"]
                or on["end_ms"] != src["end_ms"]
                or off["final_threads"] != 2
                or on["final_threads"] not in (1, 2)
                or r["clock"] != "two_threads"
                or r["arm"] != "covered_or_late"
            ):
                raise ValueError("bad schedule or unexpected arm")
            if (
                off["final"]["text"] != src["final"]
                or on["final"]["text"] != src["final"]
            ):
                raise ValueError("new final requires fresh chat")
            f0, f1 = (s["final"]["ready_ms"] - s["end_ms"] for s in (off, on))
            for trial in (off, on):
                lag = trial["final"]["began_ms"] - trial["end_ms"]
                if lag < 0 or trial["final"]["ready_ms"] < trial["final"]["began_ms"]:
                    raise ValueError("final decode clock out of order")
                dispatch_lags.append(lag)
            for preview in on["previews"]:
                submit = src["attempts"][preview["attempt"]]["submitted_ms"]
                if not submit <= preview["began_ms"] <= preview["ready_ms"]:
                    raise ValueError("preview clock out of order")
            base_final.append(f0)
            with_final.append(f1)
            final_changes.append(f1 - f0)
            overlaps += on["final_threads"] == 1
            dropped += len(on["dropped_busy"])
            reused += r["reused"]
            ok, direct = labels[src["script"], tuple(r["pieces"])]
            ordinary_ok, _ = labels[src["script"], tuple(finals[k]["pieces"])]
            if ordinary_ok != ok:
                (upgrades if ok else downgrades).append(play)
            passed += ok
            extra += r["chats"] - 1
            if r["on_ms"] is None and r["off_ms"] is None:
                continue
            offset = r["reference_to_endpoint_ms"] - r["detector_quiet_ms"]
            ordinary.append(r["off_ms"] + offset)
            shared.append(r["on_ms"] + offset)
            changes.append(r["on_ms"] - r["off_ms"])
            fast += shared[-1] <= 1500
            pass_fast += ok and shared[-1] <= 1500
            direct_fast += direct and shared[-1] <= 1500

        def ms(values):
            return [round(x, 1) for x in ranks(values)]

        output.append(
            {
                "voice": voice,
                "order": order,
                "timed": len(shared),
                "questions": len(plays),
                "overlapping_final": overlaps,
                "max_final_dispatch_lag_ms": round(max(dispatch_lags), 1),
                "dropped_busy_previews": dropped,
                "reused": reused,
                "extra_chats": extra,
                "ordinary_final_ms": ms(base_final),
                "shared_final_ms": ms(with_final),
                "paired_final_change_ms": ms(final_changes),
                "ordinary_packet_ms": ms(ordinary),
                "shared_packet_ms": ms(shared),
                "paired_packet_change_ms": ms(changes),
                "faster_pairs": sum(x < 0 for x in changes),
                "passed": passed,
                "gained_pass": upgrades,
                "lost_pass": downgrades,
                "within_1500": fast,
                "pass_within_1500": pass_fast,
                "direct_pass_within_1500": direct_fast,
            }
        )
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repeat", action="store_true")
    print(json.dumps(report(parser.parse_args().repeat), indent=2))
