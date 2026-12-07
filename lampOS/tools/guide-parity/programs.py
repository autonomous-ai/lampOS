"""The guide's programs (lampOS/dev), one row each."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

DEV = Path(__file__).resolve().parents[2] / "dev"


@dataclass(frozen=True)
class Program:
    id: str
    path: str  # under lampOS/dev: a .py file, or a page whose first Python block is the program
    timeout: float = 30.0  # then it is ended, as Ctrl-C ends it
    scenario: str | None = None
    args: tuple[str, ...] = ()


# Part 3: the lessons.
PROGRAMS = [
    Program("py01", "tutorials/01-connect.md"),
    Program("py02", "tutorials/02-topics.md"),
    Program("py03", "tutorials/03-services.md"),
    Program("py04", "tutorials/04-publish.md"),
    Program("py05", "tutorials/05-reflex.md", timeout=20, scenario="arrive"),
    Program("py06", "tutorials/06-move.md"),
    Program("py07", "tutorials/07-camera-and-mic.md"),
    Program("py08", "tutorials/08-think-fast.md"),
    Program("py09", "tutorials/09-think-slow.md", timeout=120),
]

# Rows known to differ from the real lamp, each with why. Listed in every report; they do not fail the run.
KNOWN: dict[str, str] = {}

SKILLS_LEFT_OUT = (
    "skills/01-on-your-lamp", "skills/02-first-skill", "skills/03-proactive-skills",
    "skills/04-celebrate", "skills/05-goodnight", "skills/06-plan-my-evening",
)
