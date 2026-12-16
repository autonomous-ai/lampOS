"""Historical inputs to exclude from the installed-name replay (#10966).

Call is_record(repo_relative_path) before changing names or contents. Run
--check before and after replay, including after committing. The reference
is the source of build 21434, never the moving HEAD. No network or writes.
"""
import argparse
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
BASE = "64f4a6417b372f9798561444a19a1a70c3ed590d"
# #11054 added image paths and hashes in 2d358930a0. Pin its exact blob,
# so replay cannot bless any other additions, even after a squash merge.
IMAGE = "os/deploy/image/shipped.json"
IMAGE_BLOB = "c768827444a021112e11fbfae0b1882a9ddb5031"
STABLE = "os/crates/update/tests/fixtures/21233/"

# Whole historical trees, including any scripts copied into a measurement.
# Never exclude fixtures/ or tests/ generally. Synthetic skill streams, test
# drivers and current reset plans need the same contracts as the live code.
TREES = (
    "os/docs/verification/",
    "os/docs/vi/verification/",
    "os/crates/update/tests/fixtures/",  # stable, pr2948-before, units-19-oct, old plans
    "os/crates/agent-gateway/tests/fixtures/",
    "os/crates/voice/tests/replay/",  # journal and eyes traces from recorded sessions
    "os/fixtures/memory-bench/recorded-runs/",
    "os/tools/guide-parity/real/",
    "os/tools/guide-parity/runs/",
    "os/tools/reply-eval/data/",
    "sdk/guide/tutorials/evidence/",
)
FILES = {
    "os/crates/voice/src/onboarding/skill/before_3769.toml",
    "os/crates/update/src/tap_install/claude-21365.sh",
    "os/crates/update/src/tap_install/codex-21365.sh",
    "os/crates/controls/fixtures/strip-711-README.md",
    "os/crates/tasks/tests/fixtures/openclaw-session-research.jsonl",
    "os/crates/tasks/tests/fixtures/openclaw-event-over-64k.zst",
    "os/crates/tasks/tests/fixtures/openclaw-event-toolresult.zst",
    IMAGE,  # old image paths and their approved hashes
    "os/fixtures/memory-bench/recorded-answer.json",
    "os/tools/experience-eval/kit-9199/dry-9784.txt",
    "sdk/apps/lamp-school/data/taught-2026-12-01.txt",
    "sdk/tests/goal1-lamp.md",
}
STORES = re.compile(r"os/crates/[^/]+/tests/fixtures/stores/")
KIT_RUN = re.compile(r"sdk/tests/[^/]+-\d{4}-\d{2}-\d{2}(?:/|\.txt$)")


def is_record(path):
    """True for a repository-relative path whose original spelling is evidence."""
    p = PurePosixPath(path)
    if p.is_absolute() or ".." in p.parts:
        raise ValueError(f"expected a repository-relative path: {path}")
    name = p.as_posix()
    if name.startswith(TREES) or name in FILES or STORES.match(name) or KIT_RUN.match(name):
        return True
    return name.startswith("os/docs/evaluation/") and (
        p.name.endswith("lock.json") or p.name in {"baseline-block.json", "corpus.json"}
    )


def paths(root, *args):
    result = subprocess.check_output(["git", *args], cwd=root)
    return {os.fsdecode(name) for name in result.split(b"\0") if name}


def records(root, base):
    return {p for p in paths(root, "ls-tree", "-rz", "--name-only", base) if is_record(p)}


def changed(root, base, frozen):
    # Check both views. Restoring the working copy can hide a staged rewrite.
    args = ("--no-renames", "--name-only", "-z", "--no-ext-diff", "--ignore-submodules=none", base, "--")
    changes = frozen & (paths(root, "diff", *args) | paths(root, "diff", "--cached", *args))
    if IMAGE in changes:
        index = paths(root, "ls-files", "--stage", "-z", "--", IMAGE)
        if index == {f"100644 {IMAGE_BLOB} 0\t{IMAGE}"} and not paths(
                root, "diff", "--name-only", "-z", "--", IMAGE):
            changes.remove(IMAGE)
    return changes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--list", action="store_true", help="one protected path per line")
    mode.add_argument("--check", action="store_true", help="fail on edits, deletes or moves")
    args = parser.parse_args()
    try:
        frozen = records(ROOT, BASE)
        stable = sum(p.startswith(STABLE) and p.endswith(".fixture") for p in frozen)
        if stable != 244:
            sys.exit(f"expected 244 stable 21233 fixtures, found {stable}")
        if args.list:
            for path in sorted(frozen):
                print(path)
            return
        changes = changed(ROOT, BASE, frozen)
    except subprocess.CalledProcessError:
        sys.exit(f"cannot verify records against {BASE}. Check checkout depth and Git errors above.")
    if changes:
        for path in sorted(changes):
            print(f"historical record changed: {path}", file=sys.stderr)
        sys.exit(1)
    print(f"{len(frozen)} historical files verified, including {stable} stable 21233 fixtures")


if __name__ == "__main__":
    main()
