"""Replay the frozen ten synthetic room tracks with a separate original scorer."""

import base64
import copy
import json
from pathlib import Path
import random
import subprocess
import sys
import tempfile
from zipfile import ZipFile

HERE = Path(__file__).resolve().parent
READER = HERE.parents[2] / "tools/experience-eval/acoustic.py"


def unpack(root):
    with ZipFile(HERE / "fixtures/synthetic-room.zip") as archive:
        for member in archive.namelist():
            if member.startswith("kit/"):
                archive.extract(member, root)
        ledger = json.loads(archive.read("joined.json"))
        headers = json.loads(archive.read("native-headers.json"))
        pcm = archive.read("native-samples.s16le")
    assert len(pcm) == len(headers) * 640
    blocks = [(h, m, pcm[i * 640 : (i + 1) * 640]) for i, (h, m) in enumerate(headers)]
    return ledger, blocks


def write_track(kit, blocks, losses, *, padded=False):
    path = kit / "s0/audio1/mic1_audio.jsonl"
    path.parent.mkdir(exist_ok=True)
    per_play = {i: [] for i in range(1, 11)}
    for header, meta, pcm in blocks:
        per_play[header["at_us"] // 32_000_000].append((header, meta, pcm))
    rng = random.Random(149)
    header_seq = block_seq = 0
    holes = {
        1: (641,),
        2: (230,),
        3: (70,),
        4: (640, 641),
        5: (640,),
        7: (640,),
        9: (18,),
        10: (620, 680),
    }
    with path.open("w") as f:
        for i, original in per_play.items():
            for b in range(1, 751 if losses or padded else len(original) + 1):
                if b <= len(original):
                    h, info, pcm = original[b - 1]
                else:
                    h, info, _ = original[-1]
                    pcm = b"".join(
                        rng.randint(-10, 10).to_bytes(2, "little", signed=True)
                        for _ in range(320)
                    )
                h, info = dict(h), dict(info)
                first = original[0][0]
                at = 32_000_000 * i + 20_000 * b
                h.update(
                    at_us=at,
                    at_unix_ms=first["at_unix_ms"] + (at - first["at_us"]) // 1000,
                )
                block_seq += 1
                if losses:
                    if i == 5 and b == 640:
                        header_seq += 1
                    if i == 6 and b >= 640:
                        h["boot"] = "restarted"
                    if i == 7 and b == 641:
                        h["at_us"] += 12000
                    if b in holes.get(i, ()):
                        continue
                header_seq += 1
                h["seq"], info["sequence"] = header_seq, block_seq
                payload = json.dumps(info).encode() + b"\n" + pcm
                print(
                    json.dumps(
                        {"header": h, "payload_b64": base64.b64encode(payload).decode()}
                    ),
                    file=f,
                )


def main(scorer):
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        kit = root / "kit"
        joined = root / "joined.json"
        ledger, blocks = unpack(root)

        def run(data, ok=True):
            joined.write_text(json.dumps(data))
            proc = subprocess.run(
                [sys.executable, "-I", str(READER), str(scorer), str(kit), str(joined)],
                capture_output=True,
                text=True,
            )
            if ok:
                proc.check_returncode()
                rows = json.loads(proc.stdout)["rows"]
                assert len(rows) == len(data["replies"])
                assert all(
                    "total_ms" not in r and "room_first_answer_us" not in r
                    for r in rows
                )
                return rows
            assert proc.returncode != 0 and not proc.stdout

        write_track(kit, blocks, False)
        rows = run(ledger)
        assert all(
            r["reason"] == "input_measured"
            and abs(r["difference_from_full_mark_us"]) <= 5
            for r in rows
        )
        print("10 intact synthetic inputs reproduced within 5 us")
        for field, value in (
            ("boot", "wrong"),
            ("request", 872),
            ("session", "wrong"),
            ("verdict_seq", 999),
        ):
            changed = copy.deepcopy(ledger)
            changed["replies"][0][field] = value
            run(changed, False)
        for field, value, reason in (
            ("endpoint", -1, "unverified_decision_clock"),
            ("endpoint", 12, "unverified_decision_clock"),
            ("endpoint", 2**52, "unverified_decision_clock"),
            ("answer_packet", 2**52, "unverified_decision_clock"),
            ("last_input", 10, "disagrees_with_room_edge"),
        ):
            changed = copy.deepcopy(ledger)
            changed["replies"][0]["marks_us"][field] = value
            assert run(changed)[0]["reason"] == reason
        for field, value in (
            ("warnings", ["ambiguous_identity"]),
            ("session", None),
            ("reason", "multiple_verdicts"),
        ):
            changed = copy.deepcopy(ledger)
            changed["replies"][0][field] = value
            assert run(changed)[0]["reason"] == "ineligible"
        print("12 identity, ambiguity and temporal negatives passed")
        write_track(kit, blocks, True)
        rows = run(ledger)
        assert [r["play"] for r in rows if r["reason"] == "capture_gap"] == [3, 9]
        assert sum(r["reason"] == "input_measured" for r in rows) == 8
        print("8/10 measured in the loss fixture; the two input-window gaps abstained")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
