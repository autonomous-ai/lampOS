"""The code uses the new names; the old ones may only shrink (#9961, the rename).

On a pull request: in each file outside the kept places, the lines the change
adds may not hold more old names than the lines it removes (renamed files
followed). Without --base: the number of old names left, per area.

Kept, where an old name is the point: the updater's migration code and store
map, the bus's old-to-new table, pai-env's fallback, tests and fixtures (a Rust file's
`#[cfg(test)]` part too), recorded lamp
captures, dated history lines in docs, and the page that maps old names to new.
"""
import argparse
from collections import Counter
import re
import subprocess
import sys

# `LAMP_` starts a name: not `CLAMP_TO_EDGE` or the renamed `PAI_LAMP_LINES_OWNER`, but yes after a `\n` escape ("\nLAMP_BUS=on").
OLD = re.compile(r"(?<![A-Za-z0-9_])LAMP_|(?<=\\n)LAMP_|lamp_msgs/|/opt/lampOS|/etc/lampOS|/run/lampos-|/var/lib/lampos-|/var/lib/lampOS")
# What git grep looks for first; OLD decides what counts.
GREP = "LAMP_|lamp_msgs/|/opt/lampOS|/etc/lampOS|/run/lampos-|/var/lib/lampos-|/var/lib/lampOS"
# A Rust file's unit tests: every line from its first `#[cfg(test)]` on.
CFG_TEST = r"^[[:space:]]*#\[cfg\(test\)\]"
KEPT_PREFIXES = (
    "os/crates/update/src/migration/",
    # The updater's old-to-new store map.
    "os/crates/update/src/private_stores.rs",
    "os/crates/bus/src/compat.rs",
    "os/crates/pai-env/",
    "os/docs/verification/",
    # The page that maps each old name to its new one.
    "os/docs/renamed-build.md",
    "os/docs/vi/renamed-build_vi.md",
    ".github/scripts/old-names",
)
KEPT_PARTS = {"tests", "test", "fixtures", "testdata", "test-data", "__snapshots__"}
TEST_FILE = re.compile(r"(test_.*|(.*[_.-])?tests?\.[A-Za-z0-9]+|.*\.jsonl)")
DATED = re.compile(r"\b(20\d\d-\d\d-\d\d|\d{1,2} (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\b)")


def kept(path):
    parts = path.split("/")
    return (path.startswith(KEPT_PREFIXES) or KEPT_PARTS.intersection(parts[:-1])
            or bool(TEST_FILE.fullmatch(parts[-1])))


def counted(path, line, number=0, tests=None):
    """Old names on one line that count: none in kept places, a Rust file's unit
    tests (`tests` maps a path to its first `#[cfg(test)]` line) or dated doc
    history."""
    if kept(path) or (path.endswith(".md") and DATED.search(line)):
        return 0
    if number and path in (tests or {}) and number >= tests[path]:
        return 0
    return len(OLD.findall(line))


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True).stdout.decode("utf-8", "replace")


# The item a `#[cfg(test)]` stands on is a module: `mod tests;`, `mod tests {`, `pub(crate) mod …`.
TEST_MOD = re.compile(r"\s*(pub(\([^)]*\))?\s+)?mod\s")
SKIPPED = re.compile(r"\s*(#\[|//|$)")


def unit_tests(rev=None):
    """{path: line of its first `#[cfg(test)]` that stands on a module} for the Rust files at rev (the work
    tree without one). One on a single test-only item (`#[cfg(test)] fn helper()`) doesn't start the tests,
    so the product code after it still counts (the tests-9674 review on #11581, install.rs)."""
    args = ["grep", "-n", "-z", "-A6", "-E", CFG_TEST] + ([rev] if rev else []) + ["--", "*.rs"]
    found = subprocess.run(["git", *args], capture_output=True).stdout.decode("utf-8", "replace")
    first, waiting = {}, {}
    for record in found.split("\n"):
        if record == "--" or "\0" not in record:
            continue
        path, number, text = record.split("\0", 2)
        if rev:
            path = path[len(rev) + 1:]
        if path in first:
            continue
        if re.match(CFG_TEST.replace("[[:space:]]", r"\s"), text):
            waiting.setdefault(path, int(number))
        elif path in waiting:
            if TEST_MOD.match(text):
                first[path] = waiting.pop(path)
            elif not SKIPPED.match(text):
                waiting.pop(path)
    return first


HUNK = re.compile(r"@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@")


def growth(diff, before=None, after=None):
    """Per file, old names on added lines minus those on removed lines. A file's
    header lines come only between `diff --git` and its first hunk, so a changed
    line that itself starts with `-- ` or `++ ` is never read as one. `before`
    and `after` are unit_tests() of the two sides; a removed line is judged by
    the old file's path and place, an added one by the new file's."""
    delta = Counter()
    path = old = None
    header = False
    a = b = 0
    for line in diff.splitlines():
        if line.startswith("diff --git "):
            path = old = None
            header = True
        elif header and not line.startswith("@@"):
            if line.startswith("--- "):
                old = None if line == "--- /dev/null" else line[4:].removeprefix("a/")
            elif line.startswith("+++ "):
                path = None if line == "+++ /dev/null" else line[4:].removeprefix("b/")
        elif line.startswith("@@"):
            header = False
            m = HUNK.match(line)
            a, b = int(m[1]), int(m[2])
        elif line.startswith("+"):
            if path:
                delta[path] += counted(path, line[1:], b, after)
            b += 1
        elif line.startswith("-"):
            if path or old:
                delta[path or old] -= counted(old or path, line[1:], a, before)
            a += 1
    return {p: n for p, n in delta.items() if n > 0}


def remaining():
    """Old names left in the tree, per area, outside the kept places."""
    out = git("grep", "-I", "-n", "-z", "-E", GREP)
    tests = unit_tests()
    per = Counter()
    for record in out.split("\n"):
        if not record:
            continue
        path, number, text = record.split("\0", 2)
        n = counted(path, text, int(number), tests)
        if n:
            per["/".join(path.split("/")[:2])] += n
    return per


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", help="the pull request's base, e.g. origin/main")
    args = ap.parse_args(argv)
    if args.base:
        fork = git("merge-base", args.base, "HEAD").strip()
        grown = growth(git("diff", "-M", "--unified=0", "--no-color", "--no-ext-diff", f"{fork}..HEAD"),
                       unit_tests(fork), unit_tests("HEAD"))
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
