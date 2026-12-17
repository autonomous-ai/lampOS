"""The program readers type should match the one Mirror copies."""

import ast
import json
import textwrap
from pathlib import Path

TUTORIALS = Path(__file__).resolve().parents[1]


def test_focus_timer_walkthrough_matches_the_card():
    page = (TUTORIALS / "your-first-moment.md").read_text(encoding="utf-8")
    scene = TUTORIALS.parents[1] / "scenes" / "focus-timer.json"
    moment = next(m for m in json.loads(scene.read_text(encoding="utf-8"))["moments"] if m["name"] == "focus-timer")
    shown = textwrap.dedent(page.split("```python", 1)[1].split("```", 1)[0])
    copied = "\n".join(moment["starter"])
    assert ast.dump(ast.parse(shown)) == ast.dump(ast.parse(copied))
    groups = {goal.get("group") or goal["say"] for goal in moment["goals"]}
    assert f"{len(groups)} of {len(groups)}" in page
    assert f'{moment["lasts"]} seconds' in page
    assert f'{moment["lasts"] // 2} seconds' in page
    assert moment["lasts"] / 2 < 30
