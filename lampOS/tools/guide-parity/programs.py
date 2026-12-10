"""The guide's programs (lampOS/dev), one row each."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

DEV = Path(__file__).resolve().parents[2] / "dev"


@dataclass(frozen=True)
class Program:
    id: str
    path: str  # under lampOS/dev: a .py file, a lesson (its first Python block) or a CLI page (its lm lines)
    timeout: float = 30.0  # then it is ended, as Ctrl-C ends it
    scenario: str | None = None
    args: tuple[str, ...] = ()
    steps: tuple[tuple[str, ...], ...] = ()  # run once for each, in one folder (a record, then its replay)
    tick: float = 0.0  # it looks at the world this often, in seconds: a gap may differ by one look
    edge: str = ""  # an action it repeats while something lasts: said once more or fewer in a row is the same

    @property
    def cli(self) -> bool:
        return self.path.startswith("tutorials/cli/")


# CLI lines not run: one finds a lamp by its name on the network, one opens a browser (its --no-open twin runs).
NOT_RUN = ("lm find lamp-1a2b", "lm mirror")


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
    # Part 1: the CLI pages. The timeout is each line's.
    Program("cli01", "tutorials/cli/01-at-a-glance.md"),
    Program("cli02", "tutorials/cli/02-topics.md", scenario="empty-room"),
    Program("cli03", "tutorials/cli/03-services.md"),
    Program("cli04", "tutorials/cli/04-your-topic.md"),
    Program("cli05", "tutorials/cli/05-move-and-light.md"),
    Program("cli06", "tutorials/cli/06-think-fast.md"),
    Program("cli07", "tutorials/cli/07-think-slow.md", timeout=120),
    Program("cli08", "tutorials/cli/08-mirror.md"),
    # Part 4: the full programs.
    Program("p4-hello-nod", "showcase/hello-nod/main.py", timeout=20, scenario="arrive"),
    Program("p4-new-gesture", "examples/new_gesture.py"),
    Program("p4-clap-light", "showcase/clap-light/main.py", timeout=15, scenario="claps"),
    Program("p4-see-you", "showcase/see-you/main.py", scenario="stood-up"),
    Program("p4-sound-light", "examples/sound_light.py", timeout=14, scenario="room-noise"),
    Program("p4-sitting-nudge", "examples/sitting_nudge.py", timeout=60, scenario="present", args=("--minutes", "0.1")),
    Program("p4-turn-to-face", "examples/turn_to_face.py", timeout=12, scenario="face-right", tick=0.5,
            edge="call body/gaze"),  # its own `now - last >= .5` on 0.1 s messages: 0.50 or 0.6 s a call
    Program("p4-record-replay", "examples/record_replay.py", timeout=75, scenario="present",
            steps=(("record", "m.json", "room/presence"), ("replay", "m.json"))),
    Program("p4-little-dance", "showcase/little-dance/main.py", timeout=22, scenario="music"),
    Program("p4-plan-evening", "showcase/plan-evening/main.py", timeout=360),
    Program("p4-focus-buddy", "showcase/focus-buddy/main.py", timeout=175, scenario="round", tick=1.0),
]

# Rows `lm sim` is known to differ on, each with why. Listed in every report; they do not fail an lm sim run.
KNOWN: dict[str, str] = {
    "py07": "lm sim has no camera or microphone",
    "p4-turn-to-face": "lm sim has no body/gaze service",
}

# Differences the container is known to show now and then: a row's difference that begins as one of these does
# (a regular expression) does not fail a --strict run; any other difference of the same row still does. Take a
# line out once its cause is fixed.
KNOWN_VIRTUAL: dict[str, dict[str, str]] = {
    "p4-focus-buddy": {
        r"actions: 10 virtual, 11 real; first differ at \[10\]: nothing virtual, publish focus/state real":
            "move() never returned: the program was not sent the move's \"began\" (body/gesture, new listener)",
        r"joint shoulder at the end: 0\.8[34]\d* virtual, 0\.905 real ":
            "the shoulder ends about 4 degrees short of the recording's",
        r"actions\[6\] focus/state: after 0\.\d+ s virtual, 3\.\d+ s real ":
            "the body dropped the stretch: another gesture was playing",
    },
}

SKILLS_LEFT_OUT = (
    "skills/01-on-your-lamp", "skills/02-first-skill", "skills/03-proactive-skills",
    "skills/04-celebrate", "skills/05-goodnight", "skills/06-plan-my-evening",
)
