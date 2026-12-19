"""The library's version moves with it (FT-5, the first-timer's run on 2 Dec: the start page's own
install command kept an old copy, as the version never changed, and the new first program failed).

A published build's files never change. The first change after a release takes the next version's
development number (0.1.113rc9.dev0 after 0.1.113rc8) in src/pai/_version.py and pyproject.toml
(where the robot's bridge reads it), and in ../js/package.json in npm's spelling
(0.1.113-rc.9.dev.0); later changes keep it, so no feature change edits a line here and two of them
never conflict on one (the laptop team's lead, 19 Dec).

A release commit drops `.dev0` in those three files, names the version in ../CHANGELOG.md, and
records RELEASED = (its version, its files' digest) below, all in that one commit: the test says what
to write.
"""

from __future__ import annotations

import hashlib
import json
import re
from pathlib import Path

import pytest

import pai
from pai import _version, client

HERE = Path(__file__).resolve().parents[1]
# The last published build: its version, and the digest of its files at its release. Only a release
# commit writes this line.
RELEASED = ("0.1.113rc8", "69420ac4569e9224")


def build_files() -> list[Path]:
    """What a build is made of: the library's own files (but _version.py, which names the build),
    its pyproject.toml and setup.py, the websockets the robot's bridge builds in beside it, and
    Mirror's pages, which the wheel carries for pai sim."""
    found = [HERE / "pyproject.toml", HERE / "setup.py", HERE / "README.md"]
    for folder in (HERE / "src" / "pai", HERE / "vendor", HERE.parent / "scenes", HERE.parent / "apps" / "mirror" / "dist"):
        found += [
            path
            for path in folder.rglob("*")
            if path.is_file()
            and path.name != "_version.py"
            and "__pycache__" not in path.parts
            and not path.name.startswith(".")
        ]
    return sorted(found)


def digest() -> str:
    """The build's files' digest: their paths and their bytes, a checkout's line endings aside."""
    whole = hashlib.sha256()
    for path in build_files():
        whole.update(path.relative_to(HERE.parent).as_posix().encode() + b"\0")  # from dev/: Mirror's too
        whole.update(path.read_bytes().replace(b"\r\n", b"\n") + b"\0")
    return whole.hexdigest()[:16]


def development(released: str) -> str:
    """The version a change after ``released`` takes: the next candidate's, or the next build's."""
    major, minor, build = released.split(".")
    if "rc" in build:
        build, candidate = build.split("rc")
        return f"{major}.{minor}.{build}rc{int(candidate) + 1}.dev0"
    return f"{major}.{minor}.{int(build) + 1}.dev0"


def npm(version: str) -> str:
    """A PEP 440 version in npm's spelling: 0.1.113rc9.dev0 is 0.1.113-rc.9.dev.0."""
    match = re.fullmatch(r"(\d+\.\d+\.\d+)(?:rc(\d+))?(?:\.dev(\d+))?", version)
    base, candidate, dev = match.groups()
    tags = ([f"rc.{candidate}"] if candidate else []) + ([f"dev.{dev}"] if dev else [])
    return base + ("-" + ".".join(tags) if tags else "")


def test_each_change_after_a_release_takes_the_development_version():
    released, recorded = RELEASED
    version, now = pai.__version__, digest()
    if version == released:
        if now != recorded:  # the published build's files changed; its version didn't
            nxt = development(released)
            pytest.fail(
                f"the library changed since {released} was released: set __version__ = {nxt!r} in "
                f"src/pai/_version.py, version = {nxt!r} in pyproject.toml and \"version\": {npm(nxt)!r} "
                f"in ../js/package.json, and head ../CHANGELOG.md's newest section '## {nxt} · not released'"
            )
        return
    if ".dev" not in version:  # a release commit, without its record
        pytest.fail(f"record this release in tests/test_version.py: RELEASED = ({version!r}, {now!r})")
    assert client._older(released, version), f"{version} must come after the last release, {released}"


def test_the_development_numbers_and_npm_spellings():
    assert development("0.1.113rc8") == "0.1.113rc9.dev0"
    assert development("0.1.113") == "0.1.114.dev0"
    assert [npm(v) for v in ("0.1.113", "0.1.113rc8", "0.1.113rc9.dev0", "0.1.114.dev0")] == [
        "0.1.113", "0.1.113-rc.8", "0.1.113-rc.9.dev.0", "0.1.114-dev.0"]
    assert npm(pai.__version__) == json.loads((HERE.parent / "js" / "package.json").read_text())["version"]


def test_pyproject_says_the_same_version_and_the_bridges_name_for_it():
    project = (HERE / "pyproject.toml").read_text()
    section = project.split("[project]", 1)[1].split("\n[", 1)[0]
    assert re.search(rf'^version = "{re.escape(pai.__version__)}"$', section, re.M), "pyproject.toml's version differs"
    assert re.search(rf'^name = "{_version.DISTRIBUTION}"$', section, re.M)
    assert re.fullmatch(r"0\.1\.\d+(?:rc\d+)?(?:\.dev\d+)?", pai.__version__)


def test_the_install_line_pins_the_robot_version_on_pypi():
    assert _version.install_line() == f"pip install physical-ai-sdk=={pai.__version__}"
    assert _version.install_line("0.1.113rc2") == "pip install physical-ai-sdk==0.1.113rc2"


def test_the_changelog_names_this_version_and_what_the_start_page_installs():
    dev = Path(__file__).resolve().parents[2]
    log = (dev / "CHANGELOG.md").read_text()
    assert f"\n## {pai.__version__} " in log, "say what this version has in sdk/CHANGELOG.md"
    pinned = re.search(r"physical-ai-sdk(?:\[check\])?==(0\.1\.\d+(?:rc\d+)?)", (dev / "README.md").read_text()).group(1)
    heading = next(line for line in log.splitlines() if line.startswith("## ") and pinned in line)
    assert "not released" not in heading, f"the start page installs {pinned}: it is released, say so"


def test_every_install_line_and_the_start_script_name_one_kit():
    # A release moves all of them at once, or the start script installs another kit than the pages name.
    dev = HERE.parent
    pin = r"physical-ai-sdk(?:\[check\])?==(0\.1\.\d+(?:rc\d+)?)"
    pages = {
        "README.md": 1,
        "AGENTS.md": 1,
        "guide/python-setup.md": 7,
        "guide/cli.md": 1,
        "agent-skill/physical-ai/SKILL.md": 1,
    }
    found = {page: re.findall(pin, (dev / page).read_text()) for page in pages}
    for page, count in pages.items():
        assert len(found[page]) == count, (page, found[page])
    # The hand-written front page can use the unpinned public install command.
    front_pins = re.findall(pin, (dev.parent / "README.md").read_text())
    if front_pins:
        found["../README.md"] = front_pins
    found["examples"] = re.findall(r"`physical-ai-sdk` (0\.1\.\d+(?:rc\d+)?) on", (dev / "AGENTS.md").read_text())
    found["start.sh"] = re.findall(r"^ +version=(0\.1\.\d+(?:rc\d+)?)$", (dev / "start.sh").read_text(), re.M)
    assert all(found.values()), found
    versions = {version for hits in found.values() for version in hits}
    assert len(versions) == 1, found


def test_pai_is_the_only_console_script():
    scripts = (HERE / "pyproject.toml").read_text().split("[project.scripts]", 1)[1].split("\n[", 1)[0]
    assert scripts.strip() == 'pai = "pai.cli:main"'
