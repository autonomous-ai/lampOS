"""Compare intact and damaged room windows with the pinned original exporter."""

import csv
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from verify_input_component import unpack, write_track


def damage(kit):
    with (kit / "plays-s0.tsv").open() as f:
        starts = {
            int(r["n"]): int(r["start_ns"]) // 1_000_000
            for r in csv.DictReader(f, delimiter="\t")
        }
    # First missing block in milliseconds relative to the scheduled clip.
    offsets = (-550, -500, -420, -450, -450, -200, 500, -500, -500, -500)
    room = kit / "s0/audio1/mic1_audio.jsonl"
    skipped, lost_headers, records = set(), 0, []
    for line in room.read_text().splitlines():
        rec = json.loads(line)
        h = rec["header"]
        play, at = divmod(h["at_us"], 32_000_000)
        if play not in skipped and h["at_unix_ms"] >= starts[play] + offsets[play - 1]:
            skipped.add(play)
            # On play 8 the bus header also loses a sequence.
            lost_headers += play != 8
            continue
        if (play, at) in {(4, 6_500_000), (5, 5_400_000)}:
            lost_headers += 1
            continue
        h["seq"] -= lost_headers
        if play == 9 and play in skipped:
            h["boot"] = "synthetic_restart"
        if play == 10 and play in skipped:
            h["source"] = "different"
        records.append(json.dumps(rec))
    assert len(skipped) == len(offsets)
    room.write_text("\n".join(records) + "\n")


def verify(scorer, old):
    if (
        hashlib.sha256(Path(old).read_bytes()).hexdigest()
        != "47be4d19ebb969cd83892ca6d7cc40fd01c045ea9f3a03bc29b55a456fe9e538"
    ):
        raise ValueError("expected 53967c1f6a exporter")
    new = HERE / "room_marks.py"
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        _, blocks = unpack(root)
        kit = root / "kit"
        write_track(kit, blocks, False, padded=True)

        def run(path):
            text = subprocess.check_output([sys.executable, "-IB", path, scorer, kit])
            return json.loads(text)["answered"]

        intact = run(old)
        assert len(intact) == 10 and all(r["reason"] == "measured" for r in intact)
        assert run(new) == intact
        damage(kit)
        old_gaps = run(old)
        for original, before, after in zip(intact, old_gaps, run(new), strict=True):
            if after["play"] in (1, 2, 3):
                assert before["reason"] == "capture_gap"
                assert after.pop("acoustic_basis") == "intact_after_preroll_skip"
                assert after == original
            else:
                assert after == before and after["reason"] != "measured"
        print(
            "Ten intact outputs identical; three early source skips recovered exact marks; seven invalid or later losses retained."
        )


if __name__ == "__main__":
    verify(*sys.argv[1:])
