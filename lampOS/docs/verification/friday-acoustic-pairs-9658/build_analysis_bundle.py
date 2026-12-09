"""Write a reproducible host-only Friday acoustic analysis archive from pinned Git blobs."""

import argparse
import hashlib
import io
import json
import subprocess
import tarfile
from pathlib import Path

TOOLS = "lampOS/tools/experience-eval"
DOCS = "lampOS/docs/verification"
INPUTS = (
    (
        "5657c4f81fd09b7a2897c5f03c691f53d7df8cf2",
        TOOLS,
        "scorer",
        ("score.py", "kr3_room.py", "kr3_decode.py", "acoustic.py"),
    ),
    (
        "fa5236fc5091b7e314323961e66076eec341a84d",
        f"{DOCS}/s0-room-export-9658",
        "room",
        ("room_marks.py",),
    ),
    (
        "6f886487d7be9335aa0b2e9b1e55132f469a6528",
        TOOLS,
        "timeline",
        ("holder-timeline.mjs", "join-timeline.mjs"),
    ),
    (
        "542675195f88f6872db6516fe5539544cf36bcc1",
        f"{DOCS}/provider-stage-clocks-9658",
        "clocks",
        ("read_clocks.py", "test_read_clocks.py"),
    ),
    (
        "fe1b54b8a2804178fa336294522405819764e137",
        f"{DOCS}/friday-acoustic-pairs-9658",
        "pairs",
        (
            "README.md",
            "friday-order.json",
            "verify_play_inputs.py",
            "test_verify_play_inputs.py",
            "make-block-receipt.py",
            "paired-blocks.mjs",
            "paired.mjs",
            "paired.test.mjs",
            "paired-blocks.test.mjs",
            "fixture.json",
        ),
    ),
    (
        "9ec4ee9727feafa5853cf19654e9ee2ca806044e",
        f"{DOCS}/friday-acoustic-pairs-9658",
        "pairs",
        ("whole_answer.py", "test_whole_answer.py", "arm_settings.py", "test_arm_settings.py"),
    ),
    (
        "d7f4ec2b45ed719c96046f69ca2807257c63ee00",
        f"{DOCS}/friday-acoustic-pairs-9658",
        "event",
        (
            "event-playout.md", "friday-order.json", "friday-reserve-proposal.json",
            "c-last-word-ms-400.tsv", "question-plays.tsv", "whole_answer.py",
            "event_playout.py", "event_questions.py", "friday_event_times.py",
            "friday_reserve.py", "test_event_playout.py", "test_event_questions.py",
            "test_friday_event_times.py", "test_friday_reserve.py",
        ),
    ),
)


def build():
    repo = Path(__file__).resolve().parent
    files = {}
    pins = []
    for commit, path, folder, names in INPUTS:
        for name in names:
            source = f"{path}/{name}"
            dest = f"{folder}/{name}"
            data = subprocess.run(
                ["git", "-C", str(repo), "show", f"{commit}:{source}"],
                capture_output=True,
                check=True,
            ).stdout
            files[dest] = data
            pins.append({"file": dest, "commit": commit, "source": source})
    files["sources.json"] = (json.dumps(pins, indent=2) + "\n").encode()
    files["SHA256SUMS"] = "".join(
        f"{hashlib.sha256(data).hexdigest()}  {name}\n"
        for name, data in sorted(files.items())
    ).encode()
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for name, data in sorted(files.items()):
            info = tarfile.TarInfo(f"analysis/{name}")
            info.size = len(data)
            info.mode = 0o644
            archive.addfile(info, io.BytesIO(data))
    return raw.getvalue()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    archive = build()
    with args.output.open("xb") as dest:
        dest.write(archive)
    print(hashlib.sha256(archive).hexdigest())
