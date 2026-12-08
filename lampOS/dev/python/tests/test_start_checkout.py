"""Which kit `start.sh` installs: the checkout's when it is run as a file from one, the release when
it is piped from curl. With a stand-in `uv` and `lm`: nothing is downloaded or installed."""

import os
import shutil
import subprocess
from pathlib import Path

import pytest

DEV = Path(__file__).resolve().parents[2]
START = DEV / "start.sh"
RELEASE = "https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-"
pytestmark = pytest.mark.skipif(os.name == "nt", reason="start.sh is a Mac and Linux script")


@pytest.fixture
def run(tmp_path):
    tools = tmp_path / "bin"
    tools.mkdir()
    log = tmp_path / "log"
    for name, text in (
        ("uv", f'#!/bin/sh\necho "$*" >>"{log}"\n[ "$2" != dir ] || echo "{tools}"\n'),
        ("lm", "#!/bin/sh\n"),
    ):
        (tools / name).write_text(text)
        (tools / name).chmod(0o755)

    def run(*command, cwd=tmp_path, stdin=None, **extra):
        env = {"PATH": f"{tools}:/usr/bin:/bin", "HOME": str(tmp_path), **extra}
        done = subprocess.run(
            ["sh", *command], cwd=cwd, env=env, input=stdin, capture_output=True, text=True, timeout=30
        )
        assert done.returncode == 0, done.stderr
        install = next(line for line in log.read_text().splitlines() if line.startswith("tool install"))
        log.unlink()
        return done.stdout, install

    return run


def version():
    line = next(l for l in (DEV / "python" / "pyproject.toml").read_text().splitlines() if l.startswith("version = "))
    return line.split('"')[1]


@pytest.mark.parametrize(
    "command, cwd",
    [([str(START)], None), (["start.sh"], DEV), (["./start.sh"], DEV), (["lampOS/dev/start.sh"], DEV.parents[1])],
)
def test_run_from_a_checkout_it_installs_the_checkouts_kit_built_again(run, command, cwd):
    out, install = run(*command, **({"cwd": cwd} if cwd else {}))
    assert install.endswith(f" {DEV / 'python'}")
    assert "--reinstall-package lampos-kit" in install
    assert f"kit {version()} from this checkout" in out


@pytest.mark.parametrize("command", [[], ["-s", "--", "lamp-1a2b"]])
def test_piped_it_installs_the_release_even_from_inside_a_checkout(run, command):
    out, install = run(*command, cwd=DEV, stdin=START.read_text())
    assert RELEASE in install and "--reinstall-package" not in install
    assert "from this checkout" not in out


def test_a_copy_with_no_kit_beside_it_installs_the_release(run, tmp_path):
    shutil.copy(START, tmp_path / "start.sh")
    out, install = run(str(tmp_path / "start.sh"))
    assert RELEASE in install
    assert "from this checkout" not in out


def test_a_named_wheel_wins_over_the_checkout(run):
    out, install = run(str(START), LAMPOS_KIT="other.whl")
    assert install.endswith(" other.whl")
    assert "from this checkout" not in out
