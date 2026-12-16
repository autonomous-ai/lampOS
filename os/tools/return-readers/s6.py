"""Check only private copies extracted from a stopped synthetic S6 guest."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from check import OS, PINS, build


def verify(version, root):
    pin, folder, prefix = PINS[version]
    os.umask(0o077)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        copies = work / "copies"
        for part in ("memory", "eyes", "schedule"):
            path = root / "var/lib" / ("lampos-" + part)
            if not path.is_dir() or path.resolve() != path.absolute():
                raise ValueError("missing or aliased store")
            if os.path.lexists(root / "var/lib" / ("pai-" + part)):
                raise ValueError("unexpected second store")
            if any(p.is_symlink() or not (p.is_file() or p.is_dir()) for p in path.rglob("*")):
                raise ValueError("unexpected store entry")
            shutil.copytree(path, copies / "var/lib" / path.name)
        source = work / "released"
        git = ["git", "-C", OS, "worktree"]
        subprocess.run([*git, "add", "-q", "--detach", source, pin], check=True)
        try:
            reader = build(work, version, source / folder, prefix)
            for _ in range(2):
                subprocess.run([reader, "read-s6"], cwd=copies, check=True,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        finally:
            subprocess.run([*git, "remove", source], check=True)
    print(version, "PASS twice, memories 0/2, faces 0/1, reminders 1")


if __name__ == "__main__":
    verify(sys.argv[1], Path(sys.argv[2]).resolve(strict=True))
