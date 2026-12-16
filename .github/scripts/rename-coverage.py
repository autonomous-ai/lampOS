"""Offline landing check for #10966. Run in a full integration checkout.

gh api repos/autonomous-ai/physical-ai/issues/comments/7763176856 --jq .body \
  | python3 .github/scripts/rename-coverage.py

Reviewer 1 records one evidence key per reviewed row. Define keys above the
table, e.g. "Proof A = <full commit SHA>". The commit must be on the candidate
branch after the original build. This checks review bookkeeping, not whether
the named code works. Run the updater and guest proofs independently.
"""
import hashlib
import re
import subprocess
import sys

BASE = "64f4a6417b372f9798561444a19a1a70c3ed590d"
# Pin the original name set, independent of the replay map. Reordering and
# reader notes do not change it. A scope change needs a reviewed pin update.
NAMES = "4dd8be308d62f23499a1fe4dc6447286752c388b2c6f5b63c3a1858fb2d6788e"
HEADER = "Name|Source|Reader|Risk|Handled by"


def inventory(text):
    before, marker, table = text.partition(HEADER + "\n---|---|---|---|---\n")
    if not marker or HEADER in table or HEADER in before:
        raise ValueError("expected exactly one checklist")
    evidence = {}
    for line in before.splitlines():
        if line.startswith("Proof "):
            match = re.fullmatch(r"Proof ([A-Z][A-Z0-9]*) = ([0-9a-f]{40})", line)
            if not match or match[1] in evidence:
                raise ValueError("bad or repeated proof key")
            evidence[match[1]] = match[2]

    rows = {}
    for line in table.splitlines():
        if not line.strip() or line.startswith("<!-- harness-tab:"):
            continue
        fields = line.split("|")
        if len(fields) != 6 or fields[-1] or not all(v.strip() for v in fields[1:4]):
            raise ValueError("malformed checklist row")
        name = re.fullmatch(r"`([^`]+)`", fields[0])
        if not name or name[1] in rows:
            raise ValueError("bad or repeated checklist name")
        rows[name[1]] = fields[4].strip()
    return rows, evidence


def verify(text, expected, commits):
    rows, evidence = inventory(text)
    digest = hashlib.sha256("\n".join(sorted(rows)).encode()).hexdigest()
    if digest != expected:
        raise ValueError(f"inventory changed ({len(rows)} names, sha256 {digest})")
    missing = [name for name, key in rows.items() if not key]
    if missing:
        raise ValueError(f"{len(missing)} unreviewed, starting with {', '.join(missing[:5])}")
    for name, key in rows.items():
        if key not in evidence or evidence[key] not in commits:
            raise ValueError(f"{name} lacks a proof commit on this integration branch")
    return len(rows)


def history():
    subprocess.run(["git", "merge-base", "--is-ancestor", BASE, "HEAD"], check=True)
    return set(subprocess.check_output(
        ["git", "rev-list", BASE + "..HEAD"], text=True
    ).splitlines())


if __name__ == "__main__":
    try:
        count = verify(sys.stdin.read(), NAMES, history())
    except (ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Rename coverage blocked: {error}")
    print(f"{count} names and checks have review evidence on this branch")
