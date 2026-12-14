"""The library's version, its name to pip, and where it installs from.

0.1.<n>: n counts the library's builds. Every change to it (its code, its dependencies, the
websockets the lamp's bridge builds in beside it, or the Mirror pages the wheel carries) takes the next n, here and in pyproject.toml, so
`pip install --upgrade` brings it, and `lm doctor` can tell an older copy from the lamp's own.
tests/test_version.py keeps the digest of this build's files, and fails, naming the next version,
when they change without it.
"""

from __future__ import annotations

__version__ = "0.1.105"

# Its name to pip, never PyPI's `lamp`, another project's: imported as `lamp` all the same.
DISTRIBUTION = "lampos-kit"



def install_line(version: str = __version__) -> str:
    """pip's one line that installs ``version`` of the library, or upgrades to it: its wheel on
    the GitHub release of that version (the owner, 3 Dec: one line, no lamp needed for it, never a
    branch's archive, some 600 MB a laptop, nor the lamp's /pip/). README.md's install line, which
    tests/test_guide.py checks against this."""
    wheel = f"{DISTRIBUTION.replace('-', '_')}-{version}-py3-none-any.whl"
    return f"pip install https://github.com/autonomous-ai/lampOS/releases/download/{DISTRIBUTION}-{version}/{wheel}"
