#!/usr/bin/env python3
"""From a clean checkout with this script and its workflow committed, run
python3 .github/scripts/workspace-paths.py --apply
to stage the move and path edits. Without arguments, check the working tree.
"""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess
import sys

OLD = "lampOS"
NEW = "os"
SELF = ".github/scripts/workspace-paths.py"
# Installed files, user state, systemd relative directories and old Git objects.
PROTECTED = re.compile(
    r"(?:\b(?:etc|opt|var/lib|run|opt/lampos)/|\.local/state/|@ETC@/"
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
# A literal directory can also be an entire workflow path pattern.
FILTER = re.compile(r"""(?:\bpaths(?:-ignore)?:\s*\[[^\]]*|^\s*-\s*)['"]?!?$""")
TOKEN = re.compile(r"lampOS(?=/|$|,|\]|[\s'\"|)])")


def rewrite(path, line):
    ci = path.parts[:1] == (".github",)

    def replace(match):
        left, right = line[:match.start()], line[match.end():]
        # These are installed text, not paths a build resolves. Preserve only
        # the old references inside the templates, including their edit anchors.
        name = path.as_posix()
        if ((name.startswith("os/crates/update/src/") or name == "os/crates/tasks/src/direct/tests.rs")
                and "#" in left and right.startswith(("/docs/install.md", "/docs/updates.md"))):
            return OLD
        if (name in {"skills/faq/SKILL.md", "skills/faq/knowledge.md",
                     "skills/reminders/SKILL.md", "skills/reminders/skill.toml",
                     "skills/task-news/SKILL.md", "skills/welcome-back/SKILL.md"}
                and right.startswith(("/docs/", "/skills/"))):
            return OLD
        if (name in {"os/docs/control.schema.json", "os/tools/sim-control/src/control.schema.json",
                     "os/crates/tasks/script-helper/src/lampos/control.schema.json",
                     "os/crates/tasks/script-helper/src/lampos/app.py"}
                and left.endswith("/blob/lamp-voice/")
                and right.startswith(("/docs/control.schema.json", "/docs/apps.md"))):
            return OLD
        if right.startswith("/"):
            # A sibling checkout may be called lampOS. Inside CI a relative
            # filter or script can also refer to an os subdirectory.
            clone = right.startswith(("/lampOS/", "/os/")) and (not ci or left.endswith("../"))
            if PROTECTED.search(left) or clone:
                return OLD
            # Relative paths resolved against /etc or a systemd directory.
            if left.endswith('etc.join("') or "configuration_directories," in left:
                return OLD
            # Resume rejects old Git paths. Migration fixtures are relative to /var/lib.
            if (path == Path("os/tools/resume-installed.py") and left.endswith('path.startswith("')
                    and right.startswith('/")')):
                return OLD
            if (path.parent == Path("os/crates/update/src/migration")
                    and re.match(r'/(?:voice(?:/[^"]*)?|skills|\.private)"', right)):
                return OLD
            if path == Path("os/tools/test_rename_units.py") and right.startswith('/voice/own"'):
                return OLD
            # Device test fixtures use a suffix and a relative spelling of the store.
            if path.name == "hermes_config.rs" and left.endswith('merged.matches("'):
                return OLD
            if path.as_posix().endswith("/audio/tests/it/notice.rs") and left.endswith("../../../"):
                return OLD
            if (right.startswith('/"') and
                    ("USER_AGENT" in left or path.as_posix().endswith("/weather-skill/src/lib.rs"))):
                return OLD
            if left.endswith(('replace("/', 'sub("/')) and right.startswith('/"'):
                return OLD
            if right.startswith("/lelamp "):  # two product names
                return OLD
            return NEW
        if path.parts[:2] == (".github", "workflows") and FILTER.search(left):
            return NEW
        if ARG.search(left) and "git clone" not in left:
            if left.endswith("../") and "git -C " in left:
                return OLD
            return NEW
        if re.search(r"""(?:\bcwd\s*=\s*|\bPath\(|\bPath::new\()["']$""", left):
            return NEW
        if path.name in PATH_LITERALS and left.endswith(("'", '"')) and right.startswith(("'", '"')):
            return NEW
        return OLD

    updated = TOKEN.sub(replace, line)
    # Preserve a Markdown hard break without adding trailing whitespace.
    if updated != line and updated.endswith("  \n") and path.suffix == ".md":
        return updated[:-3] + "\\\n"
    return updated


# Files a lamp installs byte for byte. Their comments still name the workspace
# by its old folder; they change only together with a real change to the unit.
AS_SHIPPED = (
    ":!os/crates/update/tests/fixtures/17946/product/lamp-setup-change.socket.fixture",
    ":!os/crates/update/tests/fixtures/21233/",
    ":!os/crates/update/tests/fixtures/agent-scripts-616f50c1ce/",
    ":!os/deploy/lamp-4ace/*.service", ":!os/deploy/lamp-52e6/*.service",
    *(f":!os/deploy/product/*.{kind}" for kind in ("service", "socket", "timer", "path", "slice", "target", "conf")),
)


def git(*args):
    return subprocess.check_output(["git", *args])


def candidates():
    # Git skips binary data and untracked build products. Preserve evidence
    # even when an archived run contains an entire copy of a source file.
    # The product's unit files are left alone too (AS_SHIPPED): a lamp installs
    # them byte for byte, so a rewritten path in a comment rewrites the unit on
    # every lamp and leaves the updater no way back to the build before it
    # (build 21365, 16 Dec 2026: 46 units changed for one comment line each).
    result = subprocess.run(["git", "grep", "-IlzF", OLD, "--", ".", ":!" + SELF,
                             ":!os/docs/verification", ":!lampOS/docs/verification", *AS_SHIPPED],
                            stdout=subprocess.PIPE)
    if result.returncode not in (0, 1):
        result.check_returncode()
    for name in result.stdout.decode().split("\0"):
        if name and not Path(name).is_symlink():
            yield Path(name)


def kit_version():
    """Keep both kit packages in step. No release, tag or install pin changes."""
    dev = Path("sdk")
    root = dev / "python"
    test = root / "tests/test_version.py"
    recorded = test.read_text()
    version, previous = re.search(r'BUILD = \("([0-9.]+)", "([0-9a-f]+)"\)', recorded).groups()
    prefix, number = version.rsplit(".", 1)
    following = f"{prefix}.{int(number) + 1}"
    changes = []
    for path, key in [(root / "pyproject.toml", "version = "),
                      (root / "src/lamp/_version.py", "__version__ = "),
                      (dev / "js/package.json", '"version": ')]:
        text = path.read_text()
        if key + f'"{version}"' not in text:
            sys.exit(f"Unexpected kit version in {path}")
        path.write_text(text.replace(key + f'"{version}"', key + f'"{following}"', 1))
        changes.append(str(path))
    # Same file set and digest as sdk/python/tests/test_version.py.
    files = [root / "pyproject.toml", root / "setup.py"]
    for folder in (root / "src/lamp", root / "vendor", dev / "apps/mirror/dist"):
        files.extend(p for p in folder.rglob("*") if p.is_file() and p.name != "_version.py"
                     and "__pycache__" not in p.parts and not p.name.startswith("."))
    digest = hashlib.sha256()
    for path in sorted(files):
        digest.update(path.relative_to(dev).as_posix().encode() + b"\0")
        digest.update(path.read_bytes().replace(b"\r\n", b"\n") + b"\0")
    test.write_text(recorded.replace(f'BUILD = ("{version}", "{previous}")',
                                     f'BUILD = ("{following}", "{digest.hexdigest()[:16]}")'))
    log = dev / "CHANGELOG.md"
    entry = f"## {following} · not released\n\n- Update source links for the move to `os/`.\n\n"
    log.write_text(log.read_text().replace(f"## {version} ", entry + f"## {version} ", 1))
    return changes + [str(test), str(log)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    apply = parser.parse_args().apply
    if git("rev-parse", "--show-prefix").strip():
        sys.exit("Run from the repository root")
    moving = Path(OLD).is_dir() and not Path(NEW).exists()
    if apply:
        if git("status", "--porcelain") or re.search(rb"^S ", git("ls-files", "-t"), re.M):
            sys.exit("Use a clean, full checkout")
        if moving:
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
    if apply and moving and any(p.startswith("sdk/python/") for p in changed):
        changed = sorted(set(changed + kit_version()))
    if apply and changed:
        git("add", "--", *changed)
    print(f"{len(changed)} files with workspace path changes")
    return int(bool(changed) and not apply)


if __name__ == "__main__":
    sys.exit(main())
