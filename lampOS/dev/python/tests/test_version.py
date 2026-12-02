"""The library's version moves with it (FT-5, the first-timer's run on 2 Dec: the start page's own
install command kept an old copy, as the version never changed, and the new first program failed).

Every change to a build's files takes the next version, in src/lamp/_version.py and pyproject.toml
(where the lamp's bridge reads it), and this BUILD renewed: the test says what to write.
"""

from __future__ import annotations

import hashlib
import re
from pathlib import Path

import pytest

import lamp
from lamp import _version

HERE = Path(__file__).resolve().parents[1]
# This build: its version, and the digest of its files.
BUILD = ("0.1.18", "8355bd0ac4e065fd")


def build_files() -> list[Path]:
    """What a build is made of: the library's own files (but _version.py, which names the build),
    its pyproject.toml, and the websockets the lamp's bridge builds in beside it."""
    found = [HERE / "pyproject.toml"]
    for folder in (HERE / "src" / "lamp", HERE / "vendor"):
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
        whole.update(path.relative_to(HERE).as_posix().encode() + b"\0")
        whole.update(path.read_bytes().replace(b"\r\n", b"\n") + b"\0")
    return whole.hexdigest()[:16]


def following(version: str) -> str:
    major, minor, build = version.split(".")
    return f"{major}.{minor}.{int(build) + 1}"


def test_each_change_to_the_library_takes_the_next_version():
    version, recorded = BUILD
    now = digest()
    if now == recorded and lamp.__version__ == version:
        return
    if lamp.__version__ == version:  # the files changed; the version didn't
        nxt = following(version)
        pytest.fail(
            f"the library changed since {version}: set __version__ = {nxt!r} in src/lamp/_version.py and "
            f"version = {nxt!r} in pyproject.toml, and BUILD = ({nxt!r}, {now!r}) in tests/test_version.py"
        )
    pytest.fail(f"record this build in tests/test_version.py: BUILD = ({lamp.__version__!r}, {now!r})")


def test_pyproject_says_the_same_version_and_the_bridges_name_for_it():
    project = (HERE / "pyproject.toml").read_text()
    section = project.split("[project]", 1)[1].split("\n[", 1)[0]
    assert re.search(rf'^version = "{re.escape(lamp.__version__)}"$', section, re.M), "pyproject.toml's version differs"
    assert re.search(rf'^name = "{_version.DISTRIBUTION}"$', section, re.M)
    assert re.fullmatch(r"0\.1\.\d+", lamp.__version__)


def test_the_install_line_from_the_lamp():
    assert _version.install_line("lamp-1a2b.local") == (
        "pip install --no-index --find-links http://lamp-1a2b.local:8765/pip/ "
        "--trusted-host lamp-1a2b.local --upgrade lampos-kit"
    )
    assert _version.install_line("127.0.0.1", 18765).startswith("pip install --no-index --find-links http://127.0.0.1:18765/pip/ ")
