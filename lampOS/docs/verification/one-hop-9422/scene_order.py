"""Rebuild the 80-play crossover on the holder from a separately pinned 20-clip inventory."""
import argparse
import csv
import hashlib
import io
import json
from pathlib import Path
import re
import sys
import wave


def build(root, inventory, expected):
    raw = inventory.read_bytes()
    if hashlib.sha256(raw).hexdigest() != expected:
        raise ValueError("inventory hash mismatch")
    table = csv.reader(io.StringIO(raw.decode("utf-8")), delimiter="\t", strict=True)
    if next(table, []) != ["scene_index", "wav", "pcm_sha256"]:
        raise ValueError("unexpected inventory columns")
    clips = []
    hashes = set()
    for index, fields in enumerate(table, 1):
        if len(fields) != 3:
            raise ValueError("incomplete clip identity")
        ordinal, name, digest = fields
        if ordinal != str(index) or index > 20 or not re.fullmatch("[0-9a-f]{64}", digest):
            raise ValueError("invalid scene index or digest")
        path = (root / name).resolve()
        if not name or Path(name).is_absolute() or not path.is_relative_to(root.resolve()):
            raise ValueError("clip is outside the supplied bank")
        with wave.open(str(path), "rb") as wav:
            if (wav.getnchannels(), wav.getsampwidth(), wav.getframerate(), wav.getcomptype()) != (1, 2, 16000, "NONE"):
                raise ValueError("unexpected clip format")
            frames = wav.getnframes()
            hasher = hashlib.sha256()
            size = 0
            while chunk := wav.readframes(65536):
                size += len(chunk)
                hasher.update(chunk)
        if frames <= 0 or size != frames * 2 or hasher.hexdigest() != digest or digest in hashes:
            raise ValueError("incomplete or duplicate PCM identity")
        hashes.add(digest)
        clips.append({"scene_index": index, "pcm_sha256": digest, "frames": frames})
    if len(clips) != 20:
        raise ValueError("expected 20 distinct scene clips")
    plays = []
    for block, arm in enumerate(("off", "on", "on", "off"), 1):
        for clip in clips:
            pair = clip["scene_index"] + (20 if block >= 3 else 0)
            plays.append(dict(attempt=len(plays) + 1, block=block, arm=arm, pair=pair, **clip))
    return {"inventory_sha256": expected, "plays": plays}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bank", type=Path)
    parser.add_argument("inventory_tsv", type=Path)
    parser.add_argument("inventory_sha256")
    args = parser.parse_args()
    try:
        result = build(args.bank, args.inventory_tsv, args.inventory_sha256)
    except (OSError, ValueError, csv.Error, EOFError, wave.Error):
        sys.exit("scene order unresolved")
    print(json.dumps(result, separators=(",", ":")))
