"""The library's version, its name to pip, and where it installs from.

0.1.<n>: n counts the library's builds. Every change to it (its code, its dependencies, or the
websockets the lamp's bridge builds in beside it) takes the next n, here and in pyproject.toml, so
`pip install --upgrade` brings it, and `lm doctor` can tell an older copy from the lamp's own.
tests/test_version.py keeps the digest of this build's files, and fails, naming the next version,
when they change without it.
"""

from __future__ import annotations

__version__ = "0.1.30"

# Its name to pip, never PyPI's `lamp`, another project's: imported as `lamp` all the same.
DISTRIBUTION = "lampos-kit"

# Without a lamp yet: from GitHub (README.md, "Set up"; tests/test_guide.py checks they agree).
FROM_GITHUB = "https://github.com/autonomous-ai/lampOS/archive/refs/heads/first/kit-integration.zip#subdirectory=lampOS/dev/python"


def install_line(name: str, port: int = 8765) -> str:
    """pip's line that installs, or upgrades to, the library a lamp's bridge serves at /pip/: the
    lamp at ``name`` (lamp-1a2b.local, or an address). --no-index keeps PyPI out of it, and
    --trusted-host lets pip read the lamp's plain-HTTP page."""
    host = f"[{name}]" if ":" in name else name
    return (
        f"pip install --no-index --find-links http://{host}:{port}/pip/ --trusted-host {host} "
        f"--upgrade {DISTRIBUTION}"
    )
