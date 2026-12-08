"""Run the unchanged and candidate exporters on the same ten synthetic plays."""

import base64
import json
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from verify_input_component import unpack, write_track


def edit_payload(path, update):
    records = []
    for line in path.read_text().splitlines():
        rec = json.loads(line)
        data = json.loads(base64.b64decode(rec["payload_b64"]))
        update(data)
        rec["payload_b64"] = base64.b64encode(json.dumps(data).encode()).decode()
        records.append(json.dumps(rec))
    path.write_text("\n".join(records) + "\n")


def damage(kit):
    bus = kit / "s0/bus"

    def late_end(event):
        if event["request"] == 5:
            event["end_us"] += 4_000_000

    def cue(event):
        if event["request"] == 9:
            event["cue_ms"] = 250

    edit_payload(bus / "voice_playout.jsonl", late_end)
    edit_payload(bus / "voice_exchange.jsonl", cue)
    holes = {
        1: {325},
        2: {325},
        3: {70},
        4: {270},
        5: {325},
        6: {335, 336},
        7: {330},
        8: set(),
        9: {350},
        10: {620},
    }
    path = kit / "s0/audio1/mic1_audio.jsonl"
    records = []
    seq = 0
    for line in path.read_text().splitlines():
        rec = json.loads(line)
        play, us = divmod(rec["header"]["at_us"], 32_000_000)
        if us // 20_000 in holes[play]:
            if play == 7:
                seq += 1
            continue
        seq += 1
        rec["header"]["seq"] = seq
        records.append(json.dumps(rec))
    path.write_text("\n".join(records) + "\n")


def main(scorer, old):
    def run(exporter):
        cmd = [sys.executable, "-I", str(exporter), scorer, str(kit)]
        proc = subprocess.run(cmd, check=True, stdout=subprocess.PIPE, text=True)
        return json.loads(proc.stdout)["answered"]

    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        _, blocks = unpack(root)
        kit = root / "kit"
        write_track(kit, blocks, False, padded=True)
        intact = run(old)
        assert len(intact) == 10 and all(r["reason"] == "measured" for r in intact)
        damage(kit)
        baseline, result = run(old), run(HERE / "room_marks.py")
        for before, after, full in zip(baseline, result, intact, strict=True):
            if after["play"] in (1, 2):
                assert before["reason"] == "capture_gap"
                assert after.pop("acoustic_basis") == "complete_answer_prefix"
                assert after == full
            else:
                assert before == after
        print(
            "Two complete answers recovered with identical sound marks; eight controls unchanged."
        )


if __name__ == "__main__":
    main(*sys.argv[1:])
