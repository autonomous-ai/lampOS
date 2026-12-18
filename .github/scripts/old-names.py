"""The code uses the new names; the old ones may only shrink (#9961, the rename).

On a pull request: in each file outside the kept places, the lines the change
adds may not hold more old names than the lines it removes (renamed files
followed). Without --base: the number of old names left, per area.

Kept, where an old name is the point: the updater's migration code, the bus's
old-to-new table, pai-env's fallback, tests and fixtures, recorded lamp
captures, dated history lines in docs, and the page that maps old names to new.
"""
import argparse
from collections import Counter
import re
import subprocess
import sys

OLD = re.compile(r"LAMP_|lamp_msgs/|/opt/lampOS|/etc/lampOS|/run/lampos-|/var/lib/lampos-|/var/lib/lampOS")
KEPT_PREFIXES = (
    "os/crates/update/src/migration/",
    "os/crates/bus/src/compat.rs",
    "os/crates/pai-env/",
    "os/docs/verification/",
    # The page that maps each old name to its new one.
    "os/docs/renamed-build.md",
    "os/docs/vi/renamed-build_vi.md",
    ".github/scripts/old-names",
)
KEPT_PARTS = {"tests", "test", "fixtures", "testdata", "test-data", "__snapshots__"}
TEST_FILE = re.compile(r"(^test_.*|.*[_.-]tests?\.[A-Za-z0-9]+$|.*\.jsonl$)")
DATED = re.compile(r"\b(20\d\d-\d\d-\d\d|\d{1,2} (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\b)")


def kept(path):
    parts = path.split("/")
    return (path.startswith(KEPT_PREFIXES) or KEPT_PARTS.intersection(parts[:-1])
            or bool(TEST_FILE.fullmatch(parts[-1])))


def counted(path, line):
    """Old names on one line that count: none in kept places or dated doc history."""
    if kept(path) or (path.endswith(".md") and DATED.search(line)):
        return 0
    return len(OLD.findall(line))


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True).stdout.decode("utf-8", "replace")


def growth(diff):
    """Per file, old names on added lines minus those on removed lines. A file's
    header lines come only between `diff --git` and its first hunk, so a changed
    line that itself starts with `-- ` or `++ ` is never read as one."""
    delta = Counter()
    path, header = None, False
    for line in diff.splitlines():
        if line.startswith("diff --git "):
            path, header = None, True
        elif header:
            if line.startswith("+++ "):
                path = None if line == "+++ /dev/null" else line[4:].removeprefix("b/")
            elif line.startswith("@@"):
                header = False
        elif line.startswith("@@"):
            continue
        elif path and line.startswith("+"):
            delta[path] += counted(path, line[1:])
        elif path and line.startswith("-"):
            delta[path] -= counted(path, line[1:])
    return {p: n for p, n in delta.items() if n > 0}


def remaining():
    """Old names left in the tree, per area, outside the kept places."""
    out = git("grep", "-I", "-n", "-z", "-E", OLD.pattern)
    per = Counter()
    for record in out.split("\n"):
        if not record:
            continue
        path, _, text = record.split("\0", 2)
        n = counted(path, text)
        if n:
            per["/".join(path.split("/")[:2])] += n
    return per


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", help="the pull request's base, e.g. origin/main")
    args = ap.parse_args(argv)
    if args.base:
        grown = growth(git("diff", "-M", "--unified=0", "--no-color", "--no-ext-diff", f"{args.base}...HEAD"))
        for path, n in sorted(grown.items()):
            print(f"{path}: {n} more old name(s) than this change removes; use the new name "
                  f"(PAI_, pai_msgs/, /opt/pai, /etc/pai, /run/pai-, /var/lib/pai-, /var/lib/pai)")
        if grown:
            return 1
        print("No file gains an old name.")
    per = remaining()
    print(f"Old names left outside the kept places: {sum(per.values())}")
    for area, n in per.most_common():
        print(f"  {n:6d}  {area}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
