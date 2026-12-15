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
# The banner: a GIF made from the lamp's video (f-banner.mp4, all 5.9 s, 1000 px, 18 fps). GitHub
# plays a GIF by itself; a video waits for a click.
GIF = "lampOS/dev/media/banner.gif"
LINK = re.compile(r"\]\((?!https?://|#|mailto:|/)([^)]+)\)")

INTRO = """# lampOS

lampOS is an operating system for robots with a living character. Our desk lamp comes first, with Reachy Mini and Unitree Go2-W next.
"""

ABOUT = """
- [Repository layout](lampOS/README.md#repository-layout)
- [Build and test](lampOS/README.md#build-and-test)
"""


# Only the front page shows the compact diagram. Both guides link to the full examples.
BUS_OVERVIEW = """```text
TOPICS    lamp-eyes   ─▶ room/presence ─▶ anyone listening            Share news without waiting.
SERVICES  lamp-voice  ─▶ schedule/call ─▶ lamp-schedule ─▶ answer     Ask once and wait for one reply.
ACTIONS   lamp-skills ─▶ voice/say     ─▶ accepted, feedback, result  Follow work and ask it to stop.
```
"""


def build(guide: str) -> str:
    """The front page: the banner GIF, then the start page with its links made relative to the root."""
    def root_link(match: re.Match[str]) -> str:
        target = match.group(1)
        if target.startswith("../"):
            return f"](lampOS/{target[3:]})"
        return f"](lampOS/dev/{target})"

    body = LINK.sub(root_link, guide)
    heading = "## How your lamp works\n\n"
    body = body.replace(heading, heading + BUS_OVERVIEW, 1)
    body = re.sub(r"^# ", "## ", body, count=1)
    return f"![The lamp, moving and lighting up]({GIF})\n\n{INTRO}\n{body.rstrip()}\n{ABOUT}"


if __name__ == "__main__":
    (ROOT / "README.md").write_text(build((DEV / "README.md").read_text()))
