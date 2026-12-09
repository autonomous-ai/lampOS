"""Compare native arm snapshots for all four blocks of the one-hop crossover."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "friday-acoustic-pairs-9658"))
from arm_settings import ONE_HOP, compare


def crossover(binary, snapshots):
    first, second, third, fourth = zip(snapshots[::2], snapshots[1::2], strict=True)
    ab = compare(binary, *first, *second, mode=ONE_HOP)
    ba = compare(binary, *fourth, *third, mode=ONE_HOP)
    if any(left["end_ns"] >= right["begin_ns"] for left, right in zip(snapshots, snapshots[1:])):
        raise ValueError("snapshots are out of playback order")

    if first[0]["system_boot"] != fourth[0]["system_boot"]:
        raise ValueError("system restarted between block pairs")
    if ab["other_config_sha256"] != ba["other_config_sha256"] or first[0]["flags"] != fourth[0]["flags"]:
        raise ValueError("other settings changed between block pairs")

    blocks = []
    seen = {}
    for number, (before, after) in enumerate((first, second, third, fourth), 1):
        invocation = before["invocation"]
        identity = (before["pid"], before["flags"][ONE_HOP])
        if invocation in seen and seen[invocation] != (number - 1, identity):
            raise ValueError("inconsistent or reused service invocation")
        seen[invocation] = (number, identity)
        blocks.append({"block": number, "arm": "on" if identity[1] == "on" else "off",
                       "invocation": invocation, "pid": before["pid"],
                       "bracket_ns": [before["end_ns"], after["begin_ns"]]})
    return {"system_boot": first[0]["system_boot"], "voice_sha256": binary,
            "other_config_sha256": ab["other_config_sha256"], "blocks": blocks}


def unique(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("duplicate observation field")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("voice_sha256")
    parser.add_argument("snapshots", type=Path, nargs=8)
    args = parser.parse_args()
    try:
        result = crossover(args.voice_sha256, [
            json.loads(path.read_bytes(), object_pairs_hook=unique) for path in args.snapshots
        ])
    except (OSError, TypeError, ValueError, KeyError):
        sys.exit("one-hop block settings unresolved")
    print(json.dumps(result, allow_nan=False))
