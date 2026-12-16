"""Physical Skills (the start page's "Build a physical skill"): the six pages and the skill folders they show (sdk/guide/tutorials/skills)."""
from __future__ import annotations

from pathlib import Path
import re

SKILLS = Path(__file__).resolve().parents[1] / "skills"
PAGES = [
    "01-on-your-lamp.md", "02-first-skill.md", "03-proactive-skills.md",
    "04-celebrate.md", "05-goodnight.md", "06-plan-my-evening.md",
]
# A file a page shows: "`folder/file`:" on its own line, then its fenced block.
SHOWN = re.compile(r"^`(?P<path>[a-z-]+/[A-Za-z_./-]+)`:[^\n]*\n\n```[a-z]*\n(?P<body>.*?)^```\n", re.S | re.M)


def test_six_pages_each_short_with_a_real_lamp_and_a_next_link():
    assert sorted(path.name for path in SKILLS.glob("*.md")) == PAGES
    for name in PAGES:
        text = (SKILLS / name).read_text()
        opening = re.match(r"^# [^\n]+\n\n## Background\n\n(.*?)\n\n", text, re.S)
        assert opening, f"{name}: the title, then Background"
        assert 2 <= len(opening.group(1).splitlines()) <= 3, name
        assert "**A real robot" in text and re.search(r"skills/call|They leave|no plan", text), name
        next_link = re.search(r"^Next → \[.+\]\(([^)]+)\)\s*$", text, re.M)
        assert next_link and text.rstrip().endswith(next_link.group(0).strip()), name
        assert (SKILLS / next_link.group(1)).is_file(), name
        for block in re.findall(r"^```sh\n(.*?)^```$", text, re.S | re.M):
            for command in filter(str.strip, block.splitlines()):
                assert command.startswith("pai "), f"{name}: {command}"
        assert "\n$ " not in text and "```console" not in text, f"{name}: a command a reader can't paste as it stands"


def test_the_files_each_page_shows_are_the_kits_folders():
    shown = {}
    for name in PAGES:
        for match in SHOWN.finditer((SKILLS / name).read_text()):
            shown[match["path"]] = match["body"]
    assert sorted(shown) == [
        "back-at-desk/SKILL.md", "back-at-desk/skill.toml",
        "celebrate/SKILL.md", "celebrate/skill.toml",
        "evening-plan/SKILL.md", "evening-plan/scripts/main.py", "evening-plan/skill.toml",
        "goodnight/SKILL.md", "goodnight/skill.toml",
        "pep-talk/SKILL.md", "pep-talk/skill.toml",
    ]
    for path, body in shown.items():
        assert (SKILLS / path).read_text() == body, path
    # Nothing else in the folders: what a page shows is the whole skill.
    files = sorted(str(path.relative_to(SKILLS)) for path in SKILLS.rglob("*") if path.is_file() and path.suffix != ".md" or path.name == "SKILL.md")
    assert files == sorted(shown), files
