"""Exercise the retained recording exporter on distinct synthetic s0 and c segments."""

import base64
import csv
import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from verify_complete_prefix import edit_payload
from verify_input_component import unpack, write_track


def add_later_plays(path, *, keep_original):
    with path.open() as stream:
        reader = csv.DictReader(stream, delimiter="\t")
        header, early = reader.fieldnames, list(reader)
    with path.open("w") as stream:
        writer = csv.DictWriter(stream, header, delimiter="\t")
        writer.writeheader()
        if keep_original:
            writer.writerows(early)
        writer.writerows(dict(row, n=80 + int(row["n"])) for row in early)


def verify_outside(path, run, output, exporter):
    original = path.read_bytes()
    last = json.loads(original.splitlines()[-1])
    header = last["header"]

    def event(delta, verdict="answered"):
        at = dict(
            header,
            seq=header["seq"] + delta,
            at_us=header["at_us"] + 90_000_000 + delta * 1000,
            at_unix_ms=header["at_unix_ms"] + 90_000 + delta,
        )
        payload = json.dumps({"request": 100 + delta, "verdict": verdict}).encode()
        return (
            json.dumps(
                dict(last, header=at, payload_b64=base64.b64encode(payload).decode())
            ).encode()
            + b"\n"
        )

    try:
        for count in (1, 2):
            path.write_bytes(original + b"".join(event(i) for i in range(1, count + 1)))
            ledger = json.loads(output(exporter, "c"))["answered"]
            outside = [r for r in ledger if r["reason"] == "outside_play_window"]
            assert [r["verdict_seq"] for r in outside] == [
                header["seq"] + i for i in range(1, count + 1)
            ]
            summary = json.loads(output(exporter, "c", "--summary"))
            assert summary["answered_verdicts"] == 10 + count
            assert summary["eligible_questions_answered"] == 10

        # Outside duplicate, inside/outside collision, and a changed verdict
        # sharing an already answered publisher identity must all refuse.
        for extra in (event(1) * 2, event(0), event(1) + event(1, "held")):
            path.write_bytes(original + extra)
            for options in ((), ("--summary",)):
                proc = run(exporter, "c", *options)
                assert (
                    proc.returncode
                    and not proc.stdout
                    and b"duplicate verdict key" in proc.stderr
                )
    finally:
        path.write_bytes(original)


def verify(scorer, original):
    if (
        hashlib.sha256(original.read_bytes()).hexdigest()
        != "47be4d19ebb969cd83892ca6d7cc40fd01c045ea9f3a03bc29b55a456fe9e538"
    ):
        raise ValueError("expected reviewed 53967c1f6a exporter")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        _, blocks = unpack(root)
        kit = root / "kit"
        write_track(kit, blocks, False, padded=True)
        shutil.copytree(kit / "s0", kit / "c")
        shutil.copyfile(kit / "plays-s0.tsv", kit / "plays-c.tsv")
        add_later_plays(kit / "plays-c.tsv", keep_original=False)
        for name in ("live-playlist.tsv", "scripts.tsv"):
            add_later_plays(kit / name, keep_original=True)
        new = HERE / "room_marks.py"

        def run(script, *segment):
            return subprocess.run(
                [sys.executable, "-IB", script, scorer, kit, *segment],
                capture_output=True,
                check=False,
            )

        def output(script, *segment):
            proc = run(script, *segment)
            proc.check_returncode()
            return proc.stdout

        prior = output(original)
        assert output(new) == output(new, "s0") == prior
        expected = json.loads(prior)
        assert len(expected["answered"]) == 10
        assert all(row["reason"] == "measured" for row in expected["answered"])
        expected["segment"], expected["unplayed"] = "c", 10
        for row in expected["answered"]:
            row["play"] += 80
        assert json.loads(output(new, "c")) == expected
        summary = json.loads(output(new, "c", "--summary"))
        latencies = sorted(
            (r["room_first_answer_us"] - r["room_last_input_us"]) / 1000
            for r in expected["answered"]
        )
        assert (summary["segment"], summary["played"], summary["unplayed"]) == (
            "c",
            10,
            10,
        )
        assert (
            summary["eligible_questions"]
            == summary["eligible_questions_answered"]
            == 10
        )
        assert summary["eligible_verdict_reasons"] == {"measured": 10}
        for tier in ("word_verified", "complete_question", "complete_direct"):
            assert summary[tier] == {
                "n": 10,
                "p50_ms": latencies[4],
                "p90_ms": latencies[8],
                "within_1500": 10,
                "basis": {"full_window": 10},
            }
        mic = kit / "c/audio1/mic1_audio.jsonl"
        mic.rename(kit / "c/audio1/mic1-other.jsonl")
        missing = json.loads(output(new, "c"))["answered"]
        assert len(missing) == 10 and all(
            r["reason"] == "missing_room_recording" for r in missing
        )
        empty = json.loads(output(new, "c", "--summary"))
        assert empty["eligible_verdict_reasons"] == {"missing_room_recording": 10}
        assert empty["complete_direct"] == {
            "n": 0,
            "p50_ms": None,
            "p90_ms": None,
            "within_1500": 0,
            "basis": {},
        }
        verify_outside(kit / "c/bus/voice_turn.jsonl", run, output, new)
        assert output(new, "s0") == prior
        (kit / "c/audio1/mic1-other.jsonl").rename(mic)
        scripts = kit / "scripts.tsv"
        with scripts.open() as stream:
            reader = csv.DictReader(stream, delimiter="\t")
            header, source = reader.fieldnames, list(reader)
        replacement = {
            82: "Hey Lamp, stop.",
            83: "Hey Lamp.",
            84: "Hey Lamp, tell me something.",
        }
        for row in source:
            if int(row["n"]) in replacement:
                row["text"] = replacement[int(row["n"])]
        with scripts.open("w") as stream:
            writer = csv.DictWriter(stream, header, delimiter="\t")
            writer.writeheader()
            writer.writerows(source)

        def change_heard(event):
            if event.get("request") == 1:
                event["text"] = "What day"
            if event.get("request") == 4:
                event["text"] = replacement[84]

        edit_payload(kit / "c/bus/voice_heard.jsonl", change_heard)
        mixed = json.loads(output(new, "c", "--summary"))
        assert mixed["eligible_questions"] == mixed["eligible_questions_answered"] == 8
        assert mixed["answered_verdicts"] == 10
        assert [
            mixed[t]["n"]
            for t in ("word_verified", "complete_question", "complete_direct")
        ] == [8, 7, 6]
        for invalid in ("S0", "../s0", ""):
            proc = run(new, invalid)
            assert proc.returncode and not proc.stdout
        (kit / "c").rename(kit / "other")
        proc = run(new, "c")
        assert proc.returncode and not proc.stdout
        print(
            "Default and explicit s0 match the reviewed bytes. Ten c plays above 80 have identical marks. Missing c mic, missing folder and invalid labels verified."
        )


if __name__ == "__main__":
    verify(*(Path(arg).resolve() for arg in sys.argv[1:]))
