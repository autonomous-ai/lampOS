"""The repository's front page is the guide's start page, under the lamp's video.

README.md at the repository's root is made from lampOS/dev/README.md by this file, so the two
never drift: after changing the start page, run `python3 lampOS/dev/root_readme.py`. The guide's
own links are made relative to the root; its tests check the front page is what this makes.
"""
from __future__ import annotations

import re
from pathlib import Path

DEV = Path(__file__).resolve().parent
ROOT = DEV.parents[1]
# The banner, a GIF made from the lamp's video (f-banner.mp4, all 5.9 s at 1000 px and 18 fps): GitHub plays
# a GIF by itself, where a video waits for a click. It is a GitHub upload, posted, so visitors see it.
GIF = "https://github.com/user-attachments/assets/GIF-PENDING"
# The overview this page took over from, as it was (3 Dec 2026).
BEFORE = "https://github.com/autonomous-ai/lampOS/blob/ad74973ba91725e5c41a35c4eef147ecf265e7cf/README.md"
LINK = re.compile(r"\]\((?!https?://|#|mailto:|/)([^)]+)\)")

ABOUT = f"""
## About this repository

lampOS, the OS every Autonomous lamp ships, is in [`lampOS/`](lampOS/README.md); this guide lives in
[`lampOS/dev/`](lampOS/dev/). The other top-level folders are V1, the earlier OS, kept for
reference; V1's home is the [`main`](../../tree/main) branch. The overview this page replaced is
[here]({BEFORE}).
"""


def build(guide: str) -> str:
    """The front page: the banner GIF, then the start page with its links made relative to the root."""
    body = LINK.sub(lambda match: f"](lampOS/dev/{match.group(1)})", guide)
    return f"![The lamp, moving and lighting up]({GIF})\n\n{body.rstrip()}\n{ABOUT}"


if __name__ == "__main__":
    (ROOT / "README.md").write_text(build((DEV / "README.md").read_text()))
