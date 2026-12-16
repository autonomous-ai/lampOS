"""The repository's front page: the demo video and the project's name, the agents it works with and the
robots it runs on, the guide's start page, then the two robots' video.

README.md at the repository's root is made from sdk/README.md by this file, so the two
never drift: after changing the start page, run `python3 sdk/root_readme.py`. The guide's
own links are made relative to the root; its tests check the front page is what this makes.
"""
from __future__ import annotations

import re
from pathlib import Path

DEV = Path(__file__).resolve().parent
ROOT = DEV.parent
# The demo video the product owner chose for the top (16 Dec 2026): Reachy Mini and the lamp talking,
# 28 s. Its bare address on a line of its own, where GitHub puts a player (a click starts it).
VIDEO = "https://github.com/user-attachments/assets/c3d3083c-ef1f-4012-be53-89b2b9959f87"
# The video that stood at the top before it, now the page's last picture.
ROBOTS_VIDEO = "https://github.com/user-attachments/assets/08a8f109-a165-4604-be5f-39e5ec9e8d11"
# The banner before the video: a GIF made from the lamp's video (f-banner.mp4, all 5.9 s, 1000 px,
# 18 fps), which played by itself. The front page no longer shows it; the file stays in the
# repository, and the guide's tests still check its size.
GIF = "sdk/media/banner.gif"
LINK = re.compile(r"\]\((?!https?://|#|mailto:|/)([^)]+)\)")

# The top's own links are written from the repository's root: build() rewrites only the guide's.
INTRO = """# PhysicalAI

**The "Android" for physical AI agents.** Give Hermes, Claude Code, Codex and other AI agents eyes, ears, a voice and a body they can control.
"""

# Works with these agents: one row at the left margin, each agent's mark over its name, linked to the
# agent's own page as CREDITS.md gives it (the product owner, 16 Dec 2026: "use their logos"). Each
# mark is the picture its maker shows on GitHub, loaded from there: no logo file is kept here.
AGENTS = """<p><b>Works with these agents</b></p>
<table>
  <tr>
    <td align="center"><a href="https://claude.com/claude-code"><img src="https://github.com/anthropics.png?size=96" alt="Anthropic's mark" height="48"><br><b>Claude Code</b></a></td>
    <td align="center"><a href="https://github.com/openai/codex"><img src="https://github.com/openai.png?size=96" alt="OpenAI's mark" height="48"><br><b>Codex</b></a></td>
    <td align="center"><a href="https://github.com/openclaw/openclaw"><img src="https://github.com/openclaw.png?size=96" alt="OpenClaw's mark" height="48"><br><b>OpenClaw</b></a></td>
    <td align="center"><a href="https://nousresearch.com"><img src="https://github.com/NousResearch.png?size=96" alt="Nous Research's mark" height="48"><br><b>Hermes</b></a></td>
  </tr>
</table>
"""

# Works with these robots: one row at the left margin, a photo over each name and nothing under it
# (the product owner, 16 Dec 2026). Every photo is a file of this repository and has one shape
# (1050 x 1237), so one height makes four equal tiles. Intern has no folder under robots/ here: its
# photo is the v1 branch's robots/intern-v2/images/intern-tile.webp, kept in media/, and its name
# leads to its own page.
ROBOTS = """<p><b>Works with these robots</b> · <a href="robots/_template">Bring your own robot</a></p>
<table>
  <tr>
    <td align="center"><a href="robots/lamp"><img src="robots/lamp/images/lamp-white.webp" alt="Lamp, a white desk lamp on a jointed arm" height="160"><br><b>Lamp</b></a></td>
    <td align="center"><a href="https://autonomous.ai/intern"><img src="sdk/media/intern.webp" alt="Intern, a black pyramid with a glowing tip" height="160"><br><b>Intern</b></a></td>
    <td align="center"><a href="robots/reachy-mini"><img src="robots/reachy-mini/images/reachy-mini.webp" alt="Reachy Mini, a small white robot with two antennas" height="160"><br><b>Reachy Mini</b></a></td>
    <td align="center"><a href="robots/unitree-go2w"><img src="robots/unitree-go2w/images/go2-w-tile.webp" alt="Unitree Go2-W, a four-legged robot on wheels" height="160"><br><b>Unitree Go2-W</b></a></td>
  </tr>
</table>
"""

# The page's last line: the start page's own "More" links, then the repository's two.
ABOUT = " · [Repository layout](os/README.md#repository-layout) · [Build and test](os/README.md#build-and-test)"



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
    """The front page: the demo video, the name and one paragraph, the agents and the robots, the start page with
    its links made relative to the root, then the two robots' video and one line of links."""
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
    # The start page ends in one line of links, "**More:** ..."; here it follows the second video.
    body, more = body.rstrip().rsplit("\n\n", 1)
    if not more.startswith("**More:** ") or "\n" in more:
        raise ValueError(f"the start page ends in {more[:40]!r}, not in its one line of links")
    return f"{VIDEO}\n\n{INTRO}\n{AGENTS}\n{ROBOTS}\n{body}\n\n{ROBOTS_VIDEO}\n\n{more}{ABOUT}\n"


if __name__ == "__main__":
    (ROOT / "README.md").write_text(build((DEV / "README.md").read_text()))
