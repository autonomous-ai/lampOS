"""Which kit `start.sh` installs: the checkout's when it is run as a file from one, the release when
it is piped from curl. With a stand-in `uv` and `pai`: nothing is downloaded or installed."""

import os
import shutil
import subprocess
from pathlib import Path

import pytest

DEV = Path(__file__).resolve().parents[2]
START = DEV / "start.sh"
RELEASE = "physical-ai-sdk=="
pytestmark = pytest.mark.skipif(os.name == "nt", reason="start.sh is a Mac and Linux script")


@pytest.fixture
def run(tmp_path):
    tools = tmp_path / "bin"
    tools.mkdir()
    log = tmp_path / "log"
    for name, text in (
        ("uv", f'#!/bin/sh\necho "$*" >>"{log}"\n[ "$2" != dir ] || echo "{tools}"\n'),
        ("pai", '#!/bin/sh\nexit "${HELLO_STATUS:-0}"\n'),
    ):
        (tools / name).write_text(text)
        (tools / name).chmod(0o755)

    def run(*command, cwd=tmp_path, stdin=None, expected=0, **extra):
        env = {"PATH": f"{tools}:/usr/bin:/bin", "HOME": str(tmp_path), **extra}
        done = subprocess.run(
            ["sh", *command], cwd=cwd, env=env, input=stdin, capture_output=True, text=True, timeout=30
        )
        assert done.returncode == expected, done.stderr
        install = next(line for line in log.read_text().splitlines() if line.startswith("tool install"))
        log.unlink()
        return done.stdout, install

    return run


def version():
    line = next(l for l in (DEV / "python" / "pyproject.toml").read_text().splitlines() if l.startswith("version = "))
    return line.split('"')[1]


@pytest.mark.parametrize(
    "command, cwd",
    [([str(START)], None), (["start.sh"], DEV), (["./start.sh"], DEV), (["sdk/start.sh"], DEV.parent)],
)
def test_run_from_a_checkout_it_installs_the_checkouts_kit_built_again(run, command, cwd):
    out, install = run(*command, **({"cwd": cwd} if cwd else {}))
    assert install.endswith(f" {DEV / 'python'}")
    assert "--reinstall-package physical-ai-sdk" in install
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


@pytest.mark.parametrize(
    "node, flags, line",
    [
        ("v22.1.0", [], None),
        ("v18.19.1", [], None),
        (None, [], "JavaScript? It needs Node 22 or newer (no node here)."),
        ("v22.1.0", ["--js"], "JavaScript: Node v22.1.0 is here."),
        ("v18.19.1", ["--js"], "JavaScript? It needs Node 22 or newer (v18.19.1 here)."),
        (None, ["--js"], "JavaScript? It needs Node 22 or newer (no node here)."),
    ],
)
def test_one_line_about_node_only_when_there_is_none_or_js_asks(run, tmp_path, node, flags, line):
    # A node of the test's own first on PATH; "none" is one that fails, whatever the machine has.
    (tmp_path / "bin" / "node").write_text(f"#!/bin/sh\necho {node}\n" if node else "#!/bin/sh\nexit 127\n")
    (tmp_path / "bin" / "node").chmod(0o755)
    (tmp_path / "bin" / "pai").write_text(f'#!/bin/sh\necho "$*" >"{tmp_path}/asked"\n')
    out, _ = run(str(START), *flags, "lamp-1a2b")
    said = [l for l in out.splitlines() if l.startswith("JavaScript")]
    assert [l[: len(line)] for l in said] == [line] if line else said == []
    assert ("&& . ~/.nvm/nvm.sh && nvm install 22" in out) == bool(line and "needs Node" in line)  # the line to paste
    assert (tmp_path / "asked").read_text() == "hello lamp-1a2b\n"  # --js never reaches pai


def test_no_robot_points_to_the_installed_simulator(run, tmp_path):
    out, _ = run(stdin=START.read_text(), HELLO_STATUS="3", expected=3)
    assert f'    "{tmp_path}/bin/pai" sim --background' in out.splitlines()
    assert "export ROBOT=" not in out
    assert "native-sim.sh" not in out
    assert "Join the same network and run pai doctor lamp-xxxx" in out
    assert "Connect SDK" not in out
