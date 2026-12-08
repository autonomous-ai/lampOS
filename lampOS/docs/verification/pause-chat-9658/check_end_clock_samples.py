"""Feed the combined End-only engine's numeric clocks through the pinned Friday reader."""

import argparse
import csv
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

READER = "5c33876dda10ddd012427d3979b94045811931aa991cbf06541954e8ee0a12f4"
CASES = {
    (False, False, False, False): "clocks_off",
    (True, False, False, False): "ordinary",
    (True, True, True, False): "matched",
    (True, True, False, False): "corrected",
    (True, False, False, True): "retried",
}


def check(reader, log):
    if hashlib.sha256(reader.read_bytes()).hexdigest() != READER:
        raise ValueError("unexpected Friday reader")
    lines = log.read_text().splitlines()
    samples = [
        json.loads(s.removeprefix("END_CLOCK_SAMPLE "))
        for s in lines
        if s.startswith("END_CLOCK_SAMPLE ")
    ]
    if len(samples) != 5 or not any(s.startswith("test result: ok.") for s in lines):
        raise ValueError("incomplete combined host run")
    labels = [
        CASES[tuple(s[k] for k in ("enabled", "offered", "exact", "retry"))]
        for s in samples
    ]
    if len(set(labels)) != len(CASES):
        raise ValueError("duplicate host case")
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        events = work / "kinds.tsv"
        ledger = work / "joined.json"
        replies = []
        with events.open("w", newline="") as dest:
            writer = csv.writer(dest, delimiter="\t")
            writer.writerow(
                ("row", "session", "slot", "at_us", "wall", "kind", "fields")
            )
            for i, s in enumerate(samples, 1):
                prefix = f"{i:08x}"
                decision = s["decision"]
                fields = ["turn=1", f"decided_at_us={decision}"]
                for key, value in (s["clocks"] or {}).items():
                    fields.append(f"provider_clocks.{key}={value}")
                writer.writerow(
                    (
                        "K",
                        prefix,
                        0,
                        s["observed"],
                        1,
                        "answer_stages",
                        " ".join(fields),
                    )
                )
                replies.append(
                    {
                        "play": i,
                        "request": 1,
                        "verdict_seq": i,
                        "boot": "host-fixture",
                        "session": prefix + "0" * 24,
                        "warnings": [],
                        "marks_us": {"endpoint": decision},
                    }
                )
        ledger.write_text(json.dumps({"room_export_present": True, "replies": replies}))
        report = json.loads(
            subprocess.check_output(
                [sys.executable, "-I", str(reader), str(events), str(ledger)]
            )
        )
    for label, sample, row in zip(labels, samples, report["rows"], strict=True):
        expected = {
            "clocks_off": "missing_provider_clocks",
            "retried": "multiple_posts",
        }.get(label, "observed")
        if row["reason"] != expected:
            raise ValueError(f"{label} misclassified")
        if label == "retried" and (
            row["http_posts"] != 2 or "post_minus_final_us" in row
        ):
            raise ValueError("ambiguous retry clocks admitted")
        if label in ("matched", "ordinary", "corrected"):
            clocks = sample["clocks"]
            residual = (
                row["dispatch_after_final_us"]
                + row["headers_after_final_us"]
                + row["text_after_final_us"]
            )
            if residual != max(
                0, clocks["first_text_delta_us"] - clocks["stt_final_ready_us"]
            ):
                raise ValueError("overlap counted twice")
            if (row["text_minus_final_us"] < 0) != (label == "matched"):
                raise ValueError("wrong side of final admission")
        print(json.dumps({"case": label, **row}))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reader", type=Path)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    check(args.reader, args.log)
