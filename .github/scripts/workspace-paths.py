#!/usr/bin/env python3
"""From a clean checkout with this script and its workflow committed, run
python3 .github/scripts/workspace-paths.py --apply
to stage the move and path edits. Without arguments, check the working tree.
"""
import argparse
from pathlib import Path
import re
import subprocess
import sys

OLD = "lampOS"
NEW = "os"
SELF = ".github/scripts/workspace-paths.py"
# Installed files, user state, systemd relative directories and old Git objects.
PROTECTED = re.compile(
    r"(?:\b(?:etc|opt|var/lib|run|opt/lampos|\.local/state|@ETC@)/"
    r"|(?:Configuration|State|Runtime|Cache|Logs)Directory="
    r"|\b[a-fA-F0-9]{7,40}[:/]"
    r"|github\.com/[^/\s]+/|autonomous-ai/)$"
)
# Path arguments without a trailing separator. A clone's default basename
# stays the repository name, even when the next argument enters its workspace.
ARG = re.compile(
    r"""(?:\bcd\s+|working-directory:\s*|--workspace\s+|check\.mjs\s+"""
    r"""|git archive HEAD README\.md\s+|(?:kit-source|src|tmp|\.\.)/)['"]?$"""
)
PATH_LITERALS = {
    "lampos-pr-crates.py", "lampos-pr-crates-test.py", "lampos-source-times.py",
    "lampos-notes.rs", "lampos-harness-pin.yml", "build_assets.py",
    "check-test.py", "virtual-lamp-run.test.js", "virtual-lamp-voice.test.js",
}
TOKEN = re.compile(r"lampOS(?=/|$|[\s'\"|)])")


def rewrite(path, line):
    def replace(match):
        left, right = line[:match.start()], line[match.end():]
        if right.startswith("/"):
            if PROTECTED.search(left) or right.startswith(("/lampOS/", "/os/")):
                return OLD
            # Relative paths resolved against /etc or a systemd directory.
            if left.endswith('etc.join("') or "configuration_directories," in left:
                return OLD
            if right.startswith("/lelamp "):  # two product names
                return OLD
            return NEW
        if ARG.search(left) and "git clone" not in left:
            if left.endswith("../") and "git -C " in left:
                return OLD
            return NEW
        if path.name in PATH_LITERALS and left.endswith(("'", '"')) and right.startswith(("'", '"')):
            return NEW
        return OLD

    updated = TOKEN.sub(replace, line)
    # Preserve a Markdown hard break without adding trailing whitespace.
    if updated != line and updated.endswith("  \n") and path.suffix == ".md":
        return updated[:-3] + "\\\n"
    return updated


def git(*args):
    return subprocess.check_output(["git", *args])


def candidates():
    # Git skips binary data and untracked build products. Preserve evidence
    # even when an archived run contains an entire copy of a source file.
    result = subprocess.run(["git", "grep", "-IlzF", OLD, "--", ".", ":!" + SELF,
                             ":!os/docs/verification", ":!lampOS/docs/verification"],
                            stdout=subprocess.PIPE)
    if result.returncode not in (0, 1):
        result.check_returncode()
    for name in result.stdout.decode().split("\0"):
        if name and not Path(name).is_symlink():
            yield Path(name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    apply = parser.parse_args().apply
    if git("rev-parse", "--show-prefix").strip():
        sys.exit("Run from the repository root")
    if apply:
        if git("status", "--porcelain") or re.search(rb"^S ", git("ls-files", "-t"), re.M):
            sys.exit("Use a clean, full checkout")
        if Path(OLD).is_dir() and not Path(NEW).exists():
            git("mv", OLD, NEW)
    if not Path("os/Cargo.toml").is_file() or git("ls-files", "--", OLD):
        sys.exit("Expected the Rust workspace only under os/")
    changed = []
    for path in candidates():
        lines = path.read_bytes().decode("utf-8", "surrogateescape").splitlines(True)
        edits = []
        for i, line in enumerate(lines):
            if OLD in line:
                updated = rewrite(path, line)
                if updated != line:
                    lines[i] = updated
                    edits.append(i + 1)
        if edits:
            changed.append(str(path))
            if apply:
                path.write_bytes("".join(lines).encode("utf-8", "surrogateescape"))
            else:
                for number in edits:
                    print(f"{path}:{number}: old workspace path")
    if apply and changed:
        git("add", "--", *changed)
    print(f"{len(changed)} files with workspace path changes")
    return int(bool(changed) and not apply)


if __name__ == "__main__":
    sys.exit(main())
