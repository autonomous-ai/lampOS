"""Check the published hashes, scene identities and 40 crossover pairs without any audio."""
import argparse
import csv
import io
import json
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from restore_scene_a import ORIGINAL, checked
from route_marks import object_fields


def verify(inventory, inventory_sha, order, order_sha):
    table = csv.reader(io.StringIO(checked(inventory, inventory_sha).decode()), delimiter="\t", strict=True)
    if next(table, []) != ["scene_index", "wav", "pcm_sha256"]:
        raise ValueError("unexpected inventory header")
    assets = {}
    for index, row in enumerate(table, 1):
        num, name, digest = row
        if (num != str(index) or name != f"A{index-1}.wav" or not re.fullmatch("[0-9a-f]{64}", digest)
                or digest in assets.values()):
            raise ValueError("unexpected scene inventory")
        assets[index] = digest
    if len(assets) != 20:
        raise ValueError("expected 20 scene identities")

    data = json.loads(checked(order, order_sha), object_pairs_hook=object_fields)
    if set(data) != {"inventory_sha256", "plays"} or data["inventory_sha256"] != inventory_sha:
        raise ValueError("order refers to a different inventory")
    original = json.loads(checked(HERE / "direct-abba.json", ORIGINAL))
    if len(data["plays"]) != 80 or len(original) != 80:
        raise ValueError("incomplete order")
    frames = {}
    for attempt, (slot, old) in enumerate(zip(data["plays"], original, strict=True), 1):
        index = int(old["fixture"][1:]) + 1
        expected_pair = index + 20 * (old["pair"] - 1)
        if (set(slot) != {"attempt", "block", "arm", "pair", "scene_index", "pcm_sha256", "frames"}
                or any(type(slot[k]) is not int for k in ("attempt", "block", "pair", "scene_index", "frames"))
                or (slot["attempt"], slot["block"], slot["arm"], slot["pair"], slot["scene_index"], slot["pcm_sha256"])
                != (attempt, old["block"], old["arm"], expected_pair, index, assets[index])
                or slot["frames"] <= 0 or frames.setdefault(index, slot["frames"]) != slot["frames"]):
            raise ValueError("slot differs from frozen crossover or its local file identity")
    return {"attempts": 80, "per_arm": 40, "matched_pairs": 40, "distinct_clips": len(frames),
            "inventory_sha256": inventory_sha, "order_sha256": order_sha,
            "unique_pcm_frames": sum(frames.values())}


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("inventory", type=Path)
    p.add_argument("inventory_sha256")
    p.add_argument("order", type=Path)
    p.add_argument("order_sha256")
    args = p.parse_args()
    try:
        print(json.dumps(verify(args.inventory, args.inventory_sha256, args.order, args.order_sha256)))
    except (ValueError, TypeError, KeyError, OSError, csv.Error):
        sys.exit("frozen scene order unresolved")
