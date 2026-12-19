"""The library's version, its name to pip, and where it installs from.

0.1.<n>: n counts the library's builds. A published build's files never change: the first change
after a release (to its code, its dependencies, the websockets the lamp's bridge builds in beside it,
or the Mirror pages the wheel carries) takes the next version's development number, as
0.1.113rc9.dev0 after 0.1.113rc8, here and in pyproject.toml, so `pip install --upgrade` brings the
next release over it, and `pai doctor` can tell an older copy from the lamp's own. Later changes keep
it. tests/test_version.py keeps the last release's version and the digest of its files, and fails,
naming the development version, when they change without it.
"""

from __future__ import annotations

__version__ = "0.1.113rc9.dev0"

# The distribution name differs from the Python import.
DISTRIBUTION = "physical-ai-sdk"


def install_line(version: str = __version__) -> str:
    """Install a particular release, including a prerelease, from PyPI."""
    return f"pip install {DISTRIBUTION}=={version}"
