"""Check the examples index, the six program cards and clean shutdown on Ctrl-C."""

import re
import time

import pytest

from program_lamp import EXAMPLES

PROGRAMS = ("hello-nod", "clap-light", "little-dance", "see-you", "plan-evening", "focus-buddy")


def test_index_lists_each_python_example_once_in_level_order():
    index = (EXAMPLES / "README.md").read_text()
    rows = re.findall(r"^\| (\d+) \| \[.+?\]\(([^)]+)\) \| `python ([^ `]+)", index, re.M)
    levels = [int(level) for level, _, _ in rows]
    assert levels == sorted(levels)
    expected = [path.name for path in EXAMPLES.glob("*.py")] + [f"{name}/main.py" for name in PROGRAMS]
    assert sorted(command for _, _, command in rows) == sorted(expected)
    for level, link, command in rows:
        target = EXAMPLES / command
        assert target.is_file()
        if target.name == "main.py":
            assert EXAMPLES / link == target.with_name("README.md")
            assert f"**Level {level} ·" in (EXAMPLES / link).read_text()
        else:
            assert link == command


@pytest.mark.parametrize("name", PROGRAMS)
def test_its_card_shows_its_code_as_it_is(name):
    card, code = (EXAMPLES / name / "README.md").read_text(), (EXAMPLES / name / "main.py").read_text()
    shown = re.search(r"^## The code\n\n```python\n(.*?)^```$", card, re.S | re.M)
    assert shown, f"{name}'s card has no code"
    assert shown.group(1) == code, f"{name}'s card shows other code than its main.py"
    lines = re.search(rf"`{name}/main\.py`, (\d+) lines", card)
    assert lines and int(lines.group(1)) == len(code.splitlines()), f"{name}'s card says another length"


@pytest.mark.parametrize("name", ("hello-nod", "clap-light", "little-dance", "see-you"))
def test_ctrl_c_ends_it_quietly(fake, run, name):
    program = run(name)
    time.sleep(2.5)  # connected, and listening
    assert program.alive(), program.lines
    assert program.interrupt() == 0
    assert not program.said("Traceback") and not program.said("KeyboardInterrupt"), program.lines
