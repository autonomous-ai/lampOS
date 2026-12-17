"""The library's version, its name to pip, and where it installs from.

0.1.<n>: n counts the library's builds. Every change to it (its code, its dependencies, the
websockets the lamp's bridge builds in beside it, or the Mirror pages the wheel carries) takes the next n, here and in pyproject.toml, so
`pip install --upgrade` brings it, and `pai doctor` can tell an older copy from the lamp's own.
tests/test_version.py keeps the digest of this build's files, and fails, naming the next version,
when they change without it.
"""

from __future__ import annotations

__version__ = "0.1.113rc8"

# The distribution name differs from the Python import.
DISTRIBUTION = "physical-ai-sdk"


def install_line(version: str = __version__) -> str:
    """Install a particular release, including a prerelease, from PyPI."""
    return f"pip install {DISTRIBUTION}=={version}"
