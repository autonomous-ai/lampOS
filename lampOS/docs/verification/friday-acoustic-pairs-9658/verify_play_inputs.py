"""Verify Friday's attempts against the retained 400-clip bank, without playing audio.

With `--three-arm`, verify the 159-case rotated order and print the inputs map
(clip -> verified WAV path, SHA-256 and original level) that friday_run.py reads.
"""

import argparse
import csv
import hashlib
import io
import json
import math
import re
from pathlib import Path, PurePosixPath

ORDER_SHA = "444a3be90a4daba811d4f47ddeec741a97ce8c0f4fbd3f7ee56b4ddd89f0a4ed"
THREE_SHA = "0277585c53ccab42e166e4c5063cc61cb9ea532b75952f578aa6768130242f11"
PLAYLIST_SHA = "3970ffa57703fa31effb8a0e459b6563416116d48e5b8e01ec24b2e1aa15932f"
SUMS_SHA = "09eafebbcbae0fdee762c2422b027c0728e960d1ecc431ca39ad2a603f8bd694"


def pinned(path, expected):
    content = path.read_bytes()
    if hashlib.sha256(content).hexdigest() != expected:
        raise ValueError(f"unexpected digest for {path.name}")
    return content


def layout(order, playlist, sums, waves):
    sources = {}
    for row in csv.DictReader(io.StringIO(playlist.decode()), delimiter="\t"):
        n = int(row["n"])
        if n in sources:
            raise ValueError("duplicate original play")
        sources[n] = row
    hashes = {}
    for line in sums.decode().splitlines():
        pair = re.fullmatch(r"([a-f0-9]{64}) [ *](.+)", line)
        if not pair:
            raise ValueError("malformed sums line")
        digest, raw_name = pair.groups()
        name = str(PurePosixPath(raw_name))
        if name in hashes:
            raise ValueError("duplicate manifest path")
        hashes[name] = digest
    reads = {}
    local = {}
    result = []
    for planned in order:
        clip = planned["clip"]
        source = sources[planned["s0_play"]]
        if (
            source["id"] != clip
            or source["label"] != "call"
            or not re.fullmatch(r"[0-9]+", clip)
        ):
            raise ValueError("playlist identity differs from frozen order")
        level = float(source["level"])
        if not math.isfinite(level) or level <= 0:
            raise ValueError("invalid original playback level")
        if clip not in reads:
            staged = f"clips/{clip}.wav"
            digest = hashes.get(staged) or hashes.get(
                str(PurePosixPath(source["file"]))
            )
            if not digest:
                raise ValueError(f"no source digest for {clip}")
            pinned(waves / f"{clip}.wav", digest)
            reads[clip] = digest
        block = planned.get("block", planned.get("phase")), planned["arm"]
        local[block] = local.get(block, 0) + 1
        result.append(
            {
                **planned,
                "local_n": local[block],
                "level": source["level"],
                "wav_sha256": reads[clip],
            }
        )
    return result


def inputs_map(rows, clips):
    """One entry per clip: the verified WAV, its digest and its single original level."""
    result = {}
    for row in rows:
        entry = {
            "wav": str((clips / f"{row['clip']}.wav").resolve()),
            "sha256": row["wav_sha256"],
            "level": float(row["level"]),
        }
        if result.setdefault(row["clip"], entry) != entry:
            raise ValueError(f"clip {row['clip']} has two levels or digests")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("live_run_wed", type=Path)
    parser.add_argument(
        "clips", type=Path, help="directory containing the retained ID.wav files"
    )
    parser.add_argument(
        "--three-arm", action="store_true", help="the 159-case rotated order"
    )
    args = parser.parse_args()
    bank = args.live_run_wed
    if args.three_arm:
        rows = layout(
            json.loads(pinned(Path(__file__).with_name("friday-three-order.json"), THREE_SHA)),
            pinned(bank / "live-playlist.tsv", PLAYLIST_SHA),
            pinned(bank / "SHA256SUMS", SUMS_SHA),
            args.clips,
        )
        print(json.dumps(inputs_map(rows, args.clips), indent=2, sort_keys=True))
        return
    rows = layout(
        json.loads(pinned(Path(__file__).with_name("friday-order.json"), ORDER_SHA)),
        pinned(bank / "live-playlist.tsv", PLAYLIST_SHA),
        pinned(bank / "SHA256SUMS", SUMS_SHA),
        args.clips,
    )
    print(
        json.dumps(
            {
                "order_sha256": ORDER_SHA,
                "playlist_sha256": PLAYLIST_SHA,
                "manifest_sha256": SUMS_SHA,
                "attempts": rows,
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
