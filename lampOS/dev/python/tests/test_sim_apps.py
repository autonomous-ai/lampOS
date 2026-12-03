"""lm deploy on the simulated lamp: its apps/* services as lamp-bridge gives them
(dev/bridge/src/apps.rs), each program run for real on this computer, LAMP the simulated lamp's."""

from __future__ import annotations

import base64
import contextlib
import os
import re
import signal
import subprocess
import sys
import time
from pathlib import Path

import pytest

import lamp
import lamp.testing
from lamp import cli
from lamp.testing import SimApps, lamp_bridge

SRC = Path(lamp.__file__).resolve().parents[1]

HELLO = """import time
import lamp

with lamp.connect():
    print(lamp.say("Hello from the lamp"))
    time.sleep(0.5)
"""


@contextlib.contextmanager
def ctrl_c_on():
    """A pytest started with SIGINT ignored (a shell's `&`) hands that on to what it starts."""
    ignored = signal.getsignal(signal.SIGINT) == signal.SIG_IGN
    if ignored:
        signal.signal(signal.SIGINT, signal.default_int_handler)
    try:
        yield
    finally:
        if ignored:
            signal.signal(signal.SIGINT, signal.SIG_IGN)


@contextlib.contextmanager
def simulated_lamp():
    with ctrl_c_on():
        sim = subprocess.Popen([sys.executable, "-m", "lamp", "sim", "--fast"],
                               env={**os.environ, "PYTHONPATH": str(SRC), "PYTHONUNBUFFERED": "1"},
                               stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        yield sim, sim.stdout.readline().strip().split("=", 1)[1]
    finally:
        if sim.poll() is None:
            sim.send_signal(signal.SIGINT)
            try:
                sim.wait(10)
            except subprocess.TimeoutExpired:
                sim.kill()


def until(ready, timeout: float = 10.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.05)


def test_lm_sim_runs_what_lm_deploy_sends(tmp_path, capsys):
    # The start page: "No lamp yet? Run lm sim, then deploy to it the same way."
    hello = tmp_path / "hello.py"
    hello.write_text(HELLO)
    with simulated_lamp() as (sim, at):
        assert cli.main(["deploy", str(hello), "--lamp", at]) == 0
        assert capsys.readouterr().out.startswith("deployed hello: 1 file, ")

        def logs() -> list[str]:
            assert cli.main(["logs", "hello", "--lamp", at]) == 0
            return capsys.readouterr().out.splitlines()

        until(lambda: "[bridge] finished (exit 0): not started again until apps/start" in logs())
        said = logs()
        assert said[0] == "[bridge] deployed" and said[1].startswith("[bridge] started, pid ")
        assert "{'outcome': 'spoken'}" in said and "[bridge] exited with code 0" in said
        assert cli.main(["apps", "--lamp", at]) == 0
        listed = capsys.readouterr().out.splitlines()
        assert listed[0].split() == ["name", "state", "pid", "restarts", "last", "exit"]
        assert listed[1].split()[:2] == ["hello", "finished"]


def test_a_program_on_the_simulated_lamp_ends_with_it(tmp_path, capsys):
    loop = tmp_path / "loop.py"
    loop.write_text("import time\nprint('on', flush=True)\nwhile True:\n    time.sleep(0.1)\n")
    with simulated_lamp() as (sim, at):
        assert cli.main(["deploy", str(loop), "--lamp", at]) == 0
        capsys.readouterr()
        with lamp.connect(at) as conn:
            until(lambda: conn.apps()[0]["state"] == "running")
            pid = conn.apps()[0]["pid"]
        os.kill(pid, 0)  # running, on this computer
        sim.send_signal(signal.SIGINT)
        assert sim.wait(10) == 0

    def gone() -> bool:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return True
        return False

    until(gone, 5)


def test_the_simulated_lamps_apps_take_what_the_bridge_takes(monkeypatch):
    monkeypatch.setattr(lamp.testing, "APP_FIRST_WAIT", 0.1)
    bridge = lamp_bridge(fast=True)
    SimApps(bridge)
    files = lambda text: {"main.py": base64.b64encode(text.encode()).decode()}  # noqa: E731
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as conn:
            for request, why in (
                ({"name": "Bad_Name", "entry": "main.py", "files": files("pass")}, "name is 1 to 32 of a-z, 0-9 and -"),
                ({"name": "ok", "entry": "../main.py", "files": files("pass")}, "entry is a relative path of the app's files"),
                ({"name": "ok", "entry": "other.py", "files": files("pass")}, "the entry other.py is not among the files"),
                ({"name": "ok", "entry": "main.py", "files": files("pass"), "restart": "never"}, 'restart is "always" or "on-failure"'),
                ({"name": "ok", "entry": "main.py", "files": {"main.py": base64.b64encode(b"#" * (5 * 1024 * 1024 + 1)).decode()}},
                 "the files are over 5242880 bytes"),
            ):
                with pytest.raises(lamp.ServiceError, match=re.escape(why)):
                    conn.call("apps/deploy", request)
            # One that fails is started again, after 1 s on a lamp (here 0.1 s), doubling.
            conn.call("apps/deploy", {"name": "fails", "entry": "main.py", "files": files("raise SystemExit(3)")})
            until(lambda: conn.apps()[0]["restarts"] >= 1)
            lines = [each["line"] for each in conn.call("apps/logs", {"name": "fails"})["lines"]]
            assert "exited with code 3" in lines and "restarting in 0.1 s" in lines
            stopped = conn.call("apps/stop", {"name": "fails"})
            assert stopped["state"] == "stopped" and stopped["pid"] is None
            assert conn.call("apps/remove", {"name": "fails"}) == {"name": "fails", "removed": True}
            assert conn.apps() == []
            assert "apps/fails/log" not in [each["topic"] for each in conn.topics()]
    finally:
        bridge.close()
