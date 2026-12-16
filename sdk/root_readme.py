"""The repository's front page: the robots' video and the project's name, the agents it works with and
the robots it runs on, then the guide's start page.

README.md at the repository's root is made from sdk/README.md by this file, so the two
never drift: after changing the start page, run `python3 sdk/root_readme.py`. The guide's
own links are made relative to the root; its tests check the front page is what this makes.
"""
from __future__ import annotations

import re
from pathlib import Path

DEV = Path(__file__).resolve().parent
ROOT = DEV.parent
# The video of the robots, the page's first line: its bare address on a line of its own, where
# GitHub puts a player (a click starts it).
VIDEO = "https://github.com/user-attachments/assets/08a8f109-a165-4604-be5f-39e5ec9e8d11"
# The banner before the video: a GIF made from the lamp's video (f-banner.mp4, all 5.9 s, 1000 px,
# 18 fps), which played by itself. The front page no longer shows it; the file stays in the
# repository, and the guide's tests still check its size.
GIF = "sdk/media/banner.gif"
LINK = re.compile(r"\]\((?!https?://|#|mailto:|/)([^)]+)\)")

# The top's own links are written from the repository's root: build() rewrites only the guide's.
INTRO = """# PhysicalAI

**The "Android" for physical AI agents.** Give Hermes, Claude Code, Codex and other AI agents eyes, ears, a voice and a body they can control.
"""

# Works with your agent: one centred line of names, each linked to the agent's own page as CREDITS.md
# gives it. It is an HTML block so that a logo can stand before each name. The next line is a note
# for that day and no part of the page:
# <!-- Logos are added when the product owner supplies files he may use: an <img> before each name. -->
AGENTS = """<p align="center">
  <b>Works with your agent:</b>
  <a href="https://claude.com/claude-code">Claude Code</a> ·
  <a href="https://github.com/openai/codex">Codex</a> ·
  <a href="https://github.com/openclaw/openclaw">OpenClaw</a> ·
  <a href="https://nousresearch.com">Hermes</a>
</p>
"""

# Runs on these robots: one row, a photo over each name and how far its support is today. Every photo
# is a file of this repository and has one shape (1050 x 1237), so one height makes four equal tiles.
# Intern has no folder under robots/ here: its photo is the v1 branch's
# robots/intern-v2/images/intern-tile.webp, kept in media/.
ROBOTS = """<p align="center"><b>Runs on these robots</b> · <a href="robots/_template">Bring your own robot</a></p>
<table align="center">
  <tr>
    <td align="center"><a href="robots/lamp"><img src="robots/lamp/images/lamp-white.webp" alt="Lamp, a white desk lamp on a jointed arm" height="160"><br><b>Lamp</b></a><br>available</td>
    <td align="center"><img src="sdk/media/intern.webp" alt="Intern, a black pyramid with a glowing tip" height="160"><br><b>Intern</b><br>coming</td>
    <td align="center"><a href="robots/reachy-mini"><img src="robots/reachy-mini/images/reachy-mini.webp" alt="Reachy Mini, a small white robot with two antennas" height="160"><br><b>Reachy Mini</b></a><br>preview</td>
    <td align="center"><a href="robots/unitree-go2w"><img src="robots/unitree-go2w/images/go2-w-tile.webp" alt="Unitree Go2-W, a four-legged robot on wheels" height="160"><br><b>Unitree Go2-W</b></a><br>in development</td>
  </tr>
</table>
"""

ABOUT = """
- [Repository layout](os/README.md#repository-layout)
- [Build and test](os/README.md#build-and-test)
"""


# The front page shows the full diagrams of topics, services and actions, the same ones as
# docs/bus.md's "Services and actions" (the product owner, 16 Dec 2026). Keep them in step with
# bus.md: a change to a diagram or the table there is copied here, character for character. The
# heading between them is one level deeper here, as the section they stand in is.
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

#### How you build for it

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
    """The front page: the video, the name and one paragraph, the agents and the robots, then the start page
    without its own title and with its links made relative to the root."""
    def root_link(match: re.Match[str]) -> str:
        target = match.group(1)
        if target.startswith("../"):
            return f"]({target[3:]})"
        return f"](sdk/{target})"

    # The front page has its own title, so the guide's, its first line, is left out: its two sections
    # ("Build a physical skill", "Build with the PhysicalAI SDK") are the front page's too.
    body, titles = re.subn(r"\A# [^\n]+\n\n", "", LINK.sub(root_link, guide))
    if titles != 1:
        raise ValueError("the start page does not begin with its title, a line of its own")
    # The review gate leaves this section out of the front page's length by this heading (DIAGRAMS in
    # .github/scripts/lampos-review-gate.py): a new name or level for it is changed there too.
    heading = "### How your robot works\n\n"
    if body.count(heading) != 1:
        raise ValueError(f"the start page has the heading {heading.strip()!r} {body.count(heading)} times, not once")
    body = body.replace(heading, heading + BUS_OVERVIEW)
    # The diagrams stand above this link on the front page, so here it only leads on to the rest.
    see = "[See the diagrams for topics, services and actions, and how to build for your robot]("
    if body.count(see) != 1:
        raise ValueError(f"the start page links {see[1:-2]!r} {body.count(see)} times, not once")
    body = body.replace(see, "[More about topics, services and actions](")
    return f"{VIDEO}\n\n{INTRO}\n{AGENTS}\n{ROBOTS}\n{body.rstrip()}\n{ABOUT}"


if __name__ == "__main__":
    (ROOT / "README.md").write_text(build((DEV / "README.md").read_text()))
