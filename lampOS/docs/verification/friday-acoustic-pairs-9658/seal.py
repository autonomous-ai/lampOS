"""Seal Friday's kit (#9658): one SHA256SUMS over every file the run and its
scorers read, the frozen order and the reviewed build checked against their
pins, and the summary the holder checks against the post.

    python3.12 -I seal.py            writes SHA256SUMS here, prints the summary
    shasum -a 256 -c SHA256SUMS      the holder's check, on the copy that runs

The sealed set is every tracked file in this folder except SHA256SUMS and
caches (the order, the run script, the readers and their tests, the README).
Numbers only.
"""

import hashlib
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from friday_run import ORDER_SHA  # noqa: E402

VOICE_SHA256 = "07b968df9d7c1c04493162f39b1eb98b673967a081a44847e96ee9544caa6f87"
BUILD = "b727b0c957"
SUMS = "SHA256SUMS"


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def tracked(folder):
    out = subprocess.run(["git", "-C", str(folder), "ls-files", "-z", "--", "."],
                         capture_output=True, check=True).stdout
    names = sorted(n for n in out.decode().split("\0") if n and "/" not in n and n != SUMS)
    if not names:
        raise SystemExit("no tracked files: run in the kit's git checkout")
    return names


def seal(folder=HERE):
    if sha(folder / "friday-three-order.json") != ORDER_SHA:
        raise SystemExit("the frozen order differs from its pin")
    readme = (folder / "README.md").read_text()
    if VOICE_SHA256 not in readme or BUILD not in readme:
        raise SystemExit("the README does not name the reviewed build")
    dirty = subprocess.run(["git", "-C", str(folder), "status", "--porcelain", "--", "."],
                           capture_output=True, text=True, check=True).stdout
    if any(line and not line.startswith("??") and not line.rstrip().endswith(SUMS) for line in dirty.splitlines()):
        raise SystemExit("a tracked kit file has changes not committed: the sums would not be HEAD's")
    names = tracked(folder)
    lines = [f"{sha(folder / n)}  {n}\n" for n in names]
    (folder / SUMS).write_text("".join(lines))
    head = subprocess.run(["git", "-C", str(folder), "rev-parse", "--short=10", "HEAD"],
                          capture_output=True, text=True, check=True).stdout.strip()
    return dict(kit=head, files=len(names), sha256sums=sha(folder / SUMS),
                order_sha256=ORDER_SHA, build=BUILD, voice_sha256=VOICE_SHA256)


if __name__ == "__main__":
    print(json.dumps(seal(), separators=(",", ":")))
