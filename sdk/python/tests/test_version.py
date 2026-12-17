"""The library's version moves with it (FT-5, the first-timer's run on 2 Dec: the start page's own
install command kept an old copy, as the version never changed, and the new first program failed).

Every change to a build's files takes the next version, in src/pai/_version.py and pyproject.toml
(where the robot's bridge reads it), and this BUILD renewed: the test says what to write.
"""

from __future__ import annotations

import hashlib
import re
from pathlib import Path

import pytest

import pai
from pai import _version

HERE = Path(__file__).resolve().parents[1]
# This build: its version, and the digest of its files.
<<<<<<< HEAD
BUILD = ("0.1.113rc5", "23dc231a02ef3a9f")
=======
BUILD = ("0.1.113rc5", "943fee2166d8c239")
>>>>>>> mirror/human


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


def following(version: str) -> str:
    major, minor, build = version.split(".")
    return f"{major}.{minor}.{int(build.split('rc')[0]) + 1}"


def test_each_change_to_the_library_takes_the_next_version():
    version, recorded = BUILD
    now = digest()
    if now == recorded and pai.__version__ == version:
        return
    if pai.__version__ == version:  # the files changed; the version didn't
        nxt = following(version)
        pytest.fail(
            f"the library changed since {version}: set __version__ = {nxt!r} in src/pai/_version.py and "
            f"version = {nxt!r} in pyproject.toml, and BUILD = ({nxt!r}, {now!r}) in tests/test_version.py"
        )
    pytest.fail(f"record this build in tests/test_version.py: BUILD = ({pai.__version__!r}, {now!r})")


def test_pyproject_says_the_same_version_and_the_bridges_name_for_it():
    project = (HERE / "pyproject.toml").read_text()
    section = project.split("[project]", 1)[1].split("\n[", 1)[0]
    assert re.search(rf'^version = "{re.escape(pai.__version__)}"$', section, re.M), "pyproject.toml's version differs"
    assert re.search(rf'^name = "{_version.DISTRIBUTION}"$', section, re.M)
    assert re.fullmatch(r"0\.1\.\d+(?:rc\d+)?", pai.__version__)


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
        "guide/python-setup.md": 5,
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
