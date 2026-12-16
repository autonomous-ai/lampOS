"""The repository's front page: the project's name and the robots' video, then the guide's start page.

README.md at the repository's root is made from sdk/README.md by this file, so the two
never drift: after changing the start page, run `python3 sdk/root_readme.py`. The guide's
own links are made relative to the root; its tests check the front page is what this makes.
"""
from __future__ import annotations

import re
from pathlib import Path

DEV = Path(__file__).resolve().parent
ROOT = DEV.parent
# The video of the robots: its bare address on a line of its own, where GitHub puts a player (a
# click starts it).
VIDEO = "https://github.com/user-attachments/assets/08a8f109-a165-4604-be5f-39e5ec9e8d11"
# The banner before the video: a GIF made from the lamp's video (f-banner.mp4, all 5.9 s, 1000 px,
# 18 fps), which played by itself. The front page no longer shows it; the file stays in the
# repository, and the guide's tests still check its size.
GIF = "sdk/media/banner.gif"
LINK = re.compile(r"\]\((?!https?://|#|mailto:|/)([^)]+)\)")

# The top's own links are written from the repository's root: build() rewrites only the guide's.
INTRO = """# PhysicalAI

**The "Android" for physical AI agents.** Give Hermes, Claude Code, Codex and other AI agents eyes, ears, a voice and a body they can control. Runs on the Lamp today, with Reachy Mini and Unitree Go2-W next. [Bring your own robot](robots/_template) · [Build a physical skill](sdk/guide/tutorials/skills/02-first-skill.md)
"""

ABOUT = """
- [Repository layout](os/README.md#repository-layout)
- [Build and test](os/README.md#build-and-test)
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
  YOUR LAPTOP                                 YOUR ROBOT
 ┌────────────────────────────┐    Wi-Fi     ┌────────────────────────────┐
 │  your program  (Python)    │              │           ┌─▶ lamp-eyes    │
 │  pai           (terminal)  │◀────────────▶│  bridge ──┼─▶ lamp-voice   │
 │  Mirror        (browser)   │              │           └─▶ lamp-body …  │
 └────────────────────────────┘              └────────────────────────────┘
               │                                            ▲
               └─────────────── pai deploy ─────────────────┘
                     your program then runs on the robot, no laptop needed
```
"""


def build(guide: str) -> str:
    """The front page: the name, one paragraph and the video, then the start page with its links made relative to the root."""
    def root_link(match: re.Match[str]) -> str:
        target = match.group(1)
        if target.startswith("../"):
            return f"]({target[3:]})"
        return f"](sdk/{target})"

    body = LINK.sub(root_link, guide)
    heading = "## How your robot works\n\n"
    body = body.replace(heading, heading + BUS_OVERVIEW, 1)
    # The diagrams stand above this link on the front page, so here it only leads on to the rest.
    see = "[See the diagrams for topics, services and actions, and how to build for your robot]("
    if body.count(see) != 1:
        raise ValueError(f"the start page links {see[1:-2]!r} {body.count(see)} times, not once")
    body = body.replace(see, "[More about topics, services and actions](")
    body = re.sub(r"^# ", "## ", body, count=1)
    return f"{INTRO}\n{VIDEO}\n\n{body.rstrip()}\n{ABOUT}"


if __name__ == "__main__":
    (ROOT / "README.md").write_text(build((DEV / "README.md").read_text()))
