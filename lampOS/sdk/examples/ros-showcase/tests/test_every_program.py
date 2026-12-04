"""What every showcase program does alike: its card shows its code as it is, line for line, with its length
said right; and Ctrl-C ends it quietly, with no traceback."""

import re
import time

import pytest

from conftest import SHOWCASE

PROGRAMS = ("hello-nod", "clap-light", "little-dance", "see-you", "plan-evening", "focus-buddy")


@pytest.mark.parametrize("name", PROGRAMS)
def test_its_card_shows_its_code_as_it_is(name):
    card, code = (SHOWCASE / name / "README.md").read_text(), (SHOWCASE / name / "main.py").read_text()
    shown = re.search(r"^## The code\n\n```python\n(.*?)^```$", card, re.S | re.M)
    assert shown, f"{name}'s card has no code"
    assert shown.group(1) == code, f"{name}'s card shows other code than its main.py"
    lines = re.search(rf"`{name}/main\.py`, (\d+) lines", card)
    assert lines and int(lines.group(1)) == len(code.splitlines()), f"{name}'s card says another length"


@pytest.mark.parametrize("name", ("hello-nod", "clap-light", pytest.param("little-dance", marks=pytest.mark.kit_ears), "see-you"))
def test_ctrl_c_ends_it_quietly(fake, run, name):
    program = run(name)
    time.sleep(2.5)  # connected, and listening
    assert program.alive(), program.lines
    assert program.interrupt() == 0
    assert not program.said("Traceback") and not program.said("KeyboardInterrupt"), program.lines
