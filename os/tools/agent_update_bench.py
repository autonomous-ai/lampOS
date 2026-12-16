"""Read-only file comparison for the updater-only leg on a disposable guest."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import stat
import sys


RECORDS = "var/lib/lampos-update"
TREES = ("etc/systemd/system", "usr/local/bin", "usr/local/lib/lampos", "usr/local/lib/pai")


def snapshot(root):
    entries = {}

    def visit(path):
        name = "/" + path.relative_to(root).as_posix()
        info = path.lstat()
        mode = info.st_mode
        if stat.S_ISDIR(mode):
            for child in path.iterdir():
                visit(child)
            return
        if stat.S_ISLNK(mode):
            value = "link " + os.readlink(path)
        elif stat.S_ISREG(mode):
            digest = hashlib.sha256()
            with path.open("rb") as stream:
                for block in iter(lambda: stream.read(1024 * 1024), b""):
                    digest.update(block)
            value = digest.hexdigest()
        else:
            raise ValueError(f"unexpected file type at {name}")
        entries[name] = [value, oct(stat.S_IMODE(mode)), info.st_uid, info.st_gid]

    for tree in TREES:
        directory = root / tree
        try:
            directory.lstat()
        except FileNotFoundError:
            if tree == "usr/local/lib/pai":
                continue
            raise
        visit(directory)
    for path in (root / RECORDS).iterdir():
        if path.name.endswith(("-install.json", "-ask.json")):
            visit(path)
    return entries


def require_baseline(root):
    for name in ("hermes", "openclaw"):
        record = root / RECORDS / f"{name}-install.json"
        if json.loads(record.read_bytes()).get("install") != "installed":
            raise ValueError(f"{name} is not installed")
        launcher = root / "usr/local/bin" / name
        if not launcher.is_file() or not launcher.stat().st_mode & 0o111:
            raise ValueError(f"missing executable launcher for {name}")
    target = root / "etc/systemd/system/lampos.target"
    if not stat.S_ISREG(target.lstat().st_mode):
        raise ValueError("expected the legacy product target")


def check_confirmation(root, sequence):
    records = root / RECORDS
    try:
        (records / "self.json").lstat()
    except FileNotFoundError:
        pass
    else:
        raise ValueError("self.json still pending")
    receipt = records / "self-confirmed-sequence"
    if not 0 < sequence < 2**64:
        raise ValueError("expected a positive 64-bit release sequence")
    if not stat.S_ISREG(receipt.lstat().st_mode):
        raise ValueError("expected a regular self-confirmed-sequence")
    if receipt.read_bytes() != str(sequence).encode("ascii"):
        raise ValueError(f"self-confirmed-sequence does not match {sequence}")


def differences(before, after):
    for path in sorted(before.keys() | after.keys()):
        if path not in before:
            yield f"added {path}"
        elif path not in after:
            yield f"removed {path}"
        elif before[path] != after[path]:
            yield f"changed {path}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--compare", type=Path, help="baseline JSON from the same guest")
    parser.add_argument("--expect-confirmed", type=int, help="signed candidate sequence")
    args = parser.parse_args()
    if args.expect_confirmed is not None and args.compare is None:
        parser.error("--expect-confirmed requires --compare")
    if args.compare is None:
        require_baseline(args.root)
        print(json.dumps(snapshot(args.root), sort_keys=True, indent=1))
        return 0
    before = json.loads(args.compare.read_bytes())
    after = snapshot(args.root)
    changes = list(differences(before, after))
    for change in changes:
        print(change)
    print(f"{len(before)} before, {len(after)} after, {len(changes)} differences")
    if args.expect_confirmed is not None:
        check_confirmation(args.root, args.expect_confirmed)
        print(f"confirmed updater sequence {args.expect_confirmed}")
    return int(bool(changes))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError) as error:
        sys.exit(f"cannot verify guest: {error}")
