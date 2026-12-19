"""The short topic list in the CLI Topics lesson, made from topics.md so it never drifts.

    python3.12 sdk/reference/lesson_topics.py           # rewrite the list in the lesson
    python3.12 sdk/reference/lesson_topics.py --check   # exit 1 if it is not what topics.md says

gen.py writes topics.md and then runs this. Each line is a topic's name, its kind and the start
of its "What it is" cell: the text before its first colon or semicolon, without notes in
parentheses that point at issues or files.
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REFERENCE = HERE / "topics.md"
LESSON = HERE.parent / "guide" / "tutorials" / "cli" / "02-topics.md"
BEGIN = "<!-- topics: made by sdk/reference/lesson_topics.py from topics.md; do not edit -->"
END = "<!-- /topics -->"

# The topics a builder reaches for first, in the order a reader meets them.
TOPICS = (
    "room/presence", "room/state", "humans/faces/tracked", "humans/posture",
    "voice/state", "voice/heard", "voice/said", "name/heard",
    "controls/touch", "controls/pet", "ears/level", "ears/sudden",
    "air/state", "eyes/light", "camera/jpeg",
    "body/joint_states", "body/gesture", "light/state", "mood/state", "think/slow/events",
)

ROW = re.compile(r"^\| \[`(?P<topic>[^`]+)`\]\(#(?P<anchor>[^)]+)\) \| `[^`]*` \| (?P<kind>\w+) \|.*\| (?P<what>[^|]+) \|$")
POINTER = re.compile(r" \([^()]*?(?:#\d|\.md\b|\.rs\b)[^()]*\)")


def short(what: str) -> str:
    text = POINTER.sub("", what.strip())
    text = re.split(r": |; ", text, maxsplit=1)[0].rstrip(" .…")
    if not text or text == "—":
        raise ValueError("no meaning")
    return text[0].upper() + text[1:] + "."


def rows(reference: str) -> dict[str, tuple[str, str, str]]:
    found = {}
    for line in reference.splitlines():
        match = ROW.match(line)
        if match:
            found[match["topic"]] = (match["anchor"], match["kind"], match["what"])
    return found


def block(reference: str) -> str:
    found = rows(reference)
    missing = [topic for topic in TOPICS if topic not in found]
    if missing:
        raise SystemExit(f"lesson_topics.py: not in topics.md: {', '.join(missing)}")
    lines = [BEGIN, "", "| Topic | Kind | What it is |", "| --- | --- | --- |"]
    for topic in TOPICS:
        anchor, kind, what = found[topic]
        lines.append(f"| [`{topic}`](../../../reference/topics.md#{anchor}) | {kind} | {short(what)} |")
    lines += ["", END]
    return "\n".join(lines)


def lesson(page: str, reference: str) -> str:
    start, stop = page.index(BEGIN), page.index(END) + len(END)
    return page[:start] + block(reference) + page[stop:]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--check", action="store_true", help="exit 1 if the lesson's list differs from topics.md")
    page = LESSON.read_text()
    made = lesson(page, REFERENCE.read_text())
    if parser.parse_args().check:
        if made != page:
            print("lesson_topics.py: not current; run python3.12 sdk/reference/lesson_topics.py", file=sys.stderr)
            return 1
        return 0
    LESSON.write_text(made)
    return 0


if __name__ == "__main__":
    sys.exit(main())
