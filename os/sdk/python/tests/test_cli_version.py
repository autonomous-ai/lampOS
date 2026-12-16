"""`lamp --version` names the SDK's version (a tester's usage error, 8 Dec)."""

import pytest

from lampos import __version__, cli


def test_lamp_says_its_version(capsys):
    with pytest.raises(SystemExit) as ended:
        cli.parser().parse_args(["--version"])
    assert ended.value.code == 0
    assert capsys.readouterr().out.startswith(f"lamp {__version__} (lampos")
