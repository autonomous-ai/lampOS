"""Case 9 host check for activation changes before the first Kept sample.

After both guest_return.py update checks, run this offline with the guest's
updater-only parent, original A capture, stopped A disk, B, C, repeat C and
stopped final disk, in that order. Each disk input is a private text export
of product activation symlink basenames, one per line, including the two
updater links. The four live inputs are the same JSON captures used by
guest_return. This compares unit membership only. Keep the independent
signature, link target, inode and boot checks.

An older factory image has no Region watch link. While switched, migration
installs pai-region.path with its wants link (Baseline::add_region_watch), and
return removes both. Every checkpoint here is switched, so pai-region.path is
expected at each one whether or not the parent had lamp-region.path. The
region_watch_added field says which case applied. parent_count and
parent_sha256 still describe the mapped parent alone.
"""

import argparse
import hashlib
import json
from pathlib import Path
import sys


UPDATER = {"lamp-update.service", "lamp-update-back.timer"}
REGION = "pai-region.path"
CATALOG = Path(__file__).resolve().parents[1] / "crates/update/src/migration/original-units.txt"


def mapping():
    pairs = dict(line.split() for line in CATALOG.read_text().splitlines())
    for part in ("openclaw-gateway", "hermes-gateway", "skill-start-dir"):
        pairs[f"lamp-{part}.service"] = f"pai-{part}.service"
    return pairs


def units(names, allowed):
    if not isinstance(names, list) or not all(isinstance(name, str) for name in names):
        raise ValueError
    found = set(names)
    if len(found) != len(names) or not found <= allowed:
        raise ValueError
    return found


def disk(path, allowed):
    found = units(path.read_text().splitlines(), allowed | UPDATER)
    if not UPDATER <= found:
        raise ValueError
    return found - UPDATER


def check(parent, a, stopped_a, b, c, repeat, final):
    # Require distinct captures even when the last two have identical bytes.
    paths = (parent, a, stopped_a, b, c, repeat, final)
    if len({(st.st_dev, st.st_ino) for st in map(Path.stat, paths)}) != len(paths):
        raise ValueError
    pairs = mapping()
    mapped = {pairs[name] for name in disk(parent, set(pairs))}
    if not {"pai.target", "pai-health.service"} <= mapped:
        raise ValueError
    region_watch_added = REGION not in mapped
    expected = mapped | {REGION}
    allowed = set(pairs.values())
    stages = {}
    for label, path in (("A", a), ("B", b), ("C", c), ("repeat", repeat)):
        capture = json.loads(path.read_bytes())
        if capture["unit_inventory"] != "product-paths-slices-v2":
            raise ValueError
        stages[label] = units(capture["enabled"], allowed)
    stages["stopped_A"] = disk(stopped_a, allowed)
    stages["stopped_final"] = disk(final, allowed)
    changes = {
        label: {"added": len(actual - expected), "lost": len(expected - actual)}
        for label, actual in stages.items() if actual != expected
    }
    digest = hashlib.sha256("".join(n + "\n" for n in sorted(mapped)).encode()).hexdigest()
    return {
        "parent_count": len(mapped),
        "parent_sha256": digest,
        "region_watch_added": region_watch_added,
        "changes": changes,
    }


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("parent", "a", "stopped_a", "b", "c", "repeat", "final"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args(argv)
    try:
        result = check(**vars(args))
    except (OSError, ValueError, KeyError, TypeError, RecursionError):
        sys.exit("missing or invalid case 9 activation evidence")
    print(json.dumps(result, sort_keys=True))
    return 1 if result["changes"] else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
