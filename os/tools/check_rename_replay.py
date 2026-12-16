"""Check a trusted installed-name rewrite in a fresh disposable clone.

Run from the repository root with Python 3.10+. Use the commit containing
the script, its map and hand edits, immediately before mechanical replay:

    python3 os/tools/check_rename_replay.py BEFORE [--expect AFTER]

AFTER is the mechanical commit alone, before follow-up fixes. To exercise
a different entry point pass --command python3 os/tools/example.py --apply.
The command runs twice at the cloned root. Only committed inputs are used.
This checks replay, not whether the map covers every consumer. Also run
rename_records.py --check on the integrated branch for historical evidence.
"""

import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile


# Independent floor: these inputs must survive even if the map omits them.
# Compare against the assembled pre-replay tree, so hand edits by the
# updater owner are separate from the mechanical change.
KEEP = (
    "os/deploy/product/lamp-update.service",
    "os/deploy/product/lamp-update-apply.service",
    "os/deploy/product/lamp-update-back.service",
    "os/deploy/product/lamp-update-back.timer",
    "os/deploy/product/settings/update.env",
    "os/deploy/units/lamp-update.service",
    "os/crates/update/src/writer_unit.rs",
    "os/crates/update/tests/fixtures/21233/",
    "os/crates/update/tests/fixtures/pr2948-before/",
    "os/crates/update/tests/fixtures/units-19-oct/",
    "os/docs/verification/",
    "os/docs/vi/verification/",
    "os/fixtures/memory-bench/recorded-runs/",
    "os/tools/guide-parity/runs/",
    "sdk/guide/tutorials/evidence/",
)


def git(root, *args, env=None):
    return subprocess.check_output(
        ["git", *args], cwd=root, env=env, text=True
    ).strip()


def snapshot(root, index):
    # An independent index sees unstaged changes, new ignored files, modes
    # and symlink targets without staging anything for the next invocation.
    env = dict(os.environ, GIT_INDEX_FILE=str(index))
    git(root, "add", "-f", "-A", "--", ".", env=env)
    return git(root, "write-tree", env=env)


def same(root, label, a, b, *paths):
    diff = git(root, "diff-tree", "-r", "--no-renames", "--name-status",
               a, b, "--", *paths)
    if diff:
        raise ValueError(f"{label}:\n{diff}")


def replay(source, before, command, expect=None, keep=KEEP):
    # In a Git hook these can redirect the clone's writes into the caller.
    for key in ("GIT_DIR", "GIT_COMMON_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE",
                "GIT_OBJECT_DIRECTORY"):
        if key in os.environ:
            raise ValueError(f"unset {key} before replay")
    before = git(source, "rev-parse", "--verify", before + "^{commit}")
    if expect:
        expect = git(source, "rev-parse", "--verify", expect + "^{tree}")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "work"
        git(source, "clone", "-q", "--shared", "--no-checkout", ".", str(root))
        git(root, "checkout", "-q", "--detach", before)
        for path in keep:
            if not (root / path).exists():
                raise ValueError(f"missing protected input: {path}")
        base = git(root, "write-tree")
        index = Path(tmp) / "snapshot"
        same(root, "checkout differs from input", base, snapshot(root, index))
        env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
        subprocess.run(command, cwd=root, env=env, check=True)
        first = snapshot(root, index)
        if first == base:
            raise ValueError("first pass changed nothing: use a pre-rename commit")
        same(root, "protected inputs changed", base, first, *keep)
        if expect:
            same(root, "replay differs from expected tree", expect, first)
        subprocess.run(command, cwd=root, env=env, check=True)
        same(root, "second pass changed files", first, snapshot(root, index))
        print(f"{before} -> {first}: protected inputs unchanged, second pass clean")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before")
    parser.add_argument("--expect")
    parser.add_argument("--command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command or [sys.executable, "os/tools/rename-installed.py", "--apply"]
    try:
        replay(Path.cwd(), args.before, command, args.expect)
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        sys.exit(str(exc))


if __name__ == "__main__":
    main()
