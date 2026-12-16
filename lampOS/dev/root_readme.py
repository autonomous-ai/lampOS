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


# The front page shows the full diagrams of topics, services and actions, the same ones as
# docs/bus.md's "Services and actions" (the product owner, 16 Dec 2026). Keep them in step with
# bus.md: a change to a diagram or the table there is copied here, character for character.
BUS_OVERVIEW = """```text
  TOPICS    One program shares news with anyone listening. Nobody waits.

     lamp-eyes ──▶ room/presence ──┬──▶ a skill
                                   └──▶ your program

  SERVICES  One program asks and waits for one answer.

     lamp-voice ──── schedule/call  "status" ──▶ lamp-schedule
     lamp-voice ◀─── 1 item ──────────────────── lamp-schedule

  ACTIONS   Start work, follow it and get one result. You can ask it to stop.

     lamp-skills ─── voice/say  "Hi there" ────▶ lamp-voice
     lamp-skills ◀── accepted, with a goal ID ── lamp-voice
     lamp-skills ◀── feedback (begun) ────────── lamp-voice
     lamp-skills ◀── result (spoken) ─────────── lamp-voice
```

| Use | When | Does the sender wait? |
|---|---|---|
| A **topic** | Share a change or the latest state | No |
| A **service** | Ask one program for a short answer | Yes, up to a time limit |
| An **action** | Start longer work such as speaking or running a task | Only for acceptance. Progress and the result follow separately |

### How you build for it

```text
  YOUR LAPTOP                                 YOUR LAMP
 ┌────────────────────────────┐    Wi-Fi     ┌────────────────────────────┐
 │  your program  (Python)    │              │           ┌─▶ lamp-eyes    │
 │  lm            (terminal)  │◀────────────▶│  bridge ──┼─▶ lamp-voice   │
 │  Mirror        (browser)   │              │           └─▶ lamp-body …  │
 └────────────────────────────┘              └────────────────────────────┘
               │                                            ▲
               └──────────────── lm deploy ─────────────────┘
                     your program then runs on the lamp, no laptop needed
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
    # The diagrams stand above this link on the front page, so here it only leads on to the rest.
    see = "[See the diagrams for topics, services and actions, and how to build for your lamp]("
    if body.count(see) != 1:
        raise ValueError(f"the start page links {see[1:-2]!r} {body.count(see)} times, not once")
    body = body.replace(see, "[More about topics, services and actions](")
    body = re.sub(r"^# ", "## ", body, count=1)
    return f"![The lamp, moving and lighting up]({GIF})\n\n{INTRO}\n{body.rstrip()}\n{ABOUT}"


if __name__ == "__main__":
    (ROOT / "README.md").write_text(build((DEV / "README.md").read_text()))
