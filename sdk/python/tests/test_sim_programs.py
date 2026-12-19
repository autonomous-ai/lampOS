"""pai sim --programs-by: the simulator's programs run through a host (pai sim programs), as the host's
user, with the host's HOME, USER, LOGNAME and TMPDIR. Here host and simulator are one user (a test can't
switch users); the host's check of who asks is tested with a user it isn't told to take."""

from __future__ import annotations

import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import pytest

import pai
from pai.testing import SimApps, lamp_bridge

pytestmark = pytest.mark.skipif(os.name != "posix", reason="Unix sockets and users")

LIBRARY = str(Path(pai.__file__).resolve().parent.parent)


def until(ready, timeout: float = 15.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.05)


@pytest.fixture
def host(tmp_path):
    """A program host in a process of its own, its HOME and TMPDIR its own: (socket, process, its home)."""
    short = Path(tempfile.mkdtemp(prefix="ph"))  # (a Unix socket's path is short: macOS's tmp_path is not)
    home, tmp = tmp_path / "host-home", tmp_path / "host-tmp"
    home.mkdir()
    tmp.mkdir()
    started = []

    def start(allowed: int | None = None) -> tuple[str, subprocess.Popen, Path]:
        path = str(short / "host.sock")
        process = subprocess.Popen(
            [sys.executable, "-c", "import sys; from pai import sim_programs; sim_programs.serve(sys.argv[1], int(sys.argv[2]))",
             path, str(os.getuid() if allowed is None else allowed)],
            env=dict(os.environ, PYTHONPATH=LIBRARY, HOME=str(home), TMPDIR=str(tmp)))
        started.append(process)
        until(lambda: os.path.exists(path))
        return path, process, home

    yield start
    for process in started:
        process.kill()
        process.wait()
    shutil.rmtree(short, ignore_errors=True)


def logs(conn, name: str) -> list[str]:
    return [each["line"] for each in conn.call("apps/logs", {"name": name})["lines"]]


def alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


def test_a_program_runs_through_the_host_with_the_hosts_home_and_stops(host, tmp_path):
    path, _process, home = host()
    program = tmp_path / "where.py"
    program.write_text("import os, time\nprint('home', os.environ['HOME'], os.getpid(), flush=True)\n"
                       "print('tmp', os.environ['TMPDIR'], flush=True)\nwhile True: time.sleep(1)\n")
    bridge = lamp_bridge(fast=True)
    apps = SimApps(bridge, programs_by=path)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            done = conn.deploy(program)
            until(lambda: any(line.startswith("tmp ") for line in logs(conn, done["name"])))
            said = logs(conn, done["name"])
            home_line = next(line for line in said if line.startswith("home "))
            assert home_line.split()[1] == str(home), said
            assert next(line for line in said if line.startswith("tmp ")).split()[1] == str(tmp_path / "host-tmp")
            pid = int(home_line.split()[2])
            assert conn.apps()[0]["pid"] == pid
            assert conn.call("apps/stop", {"name": done["name"]})["state"] == "stopped"
            until(lambda: not alive(pid))
            # its folder: read by the host's user, written by none but the simulator's
            folder = apps.root / done["name"]
            assert [oct(path.stat().st_mode & 0o777) for path in (apps.root, folder, folder / "where.py")] == ["0o755", "0o755", "0o644"]
    finally:
        bridge.close()


def test_a_program_exiting_is_said_as_before(host, tmp_path):
    path, _process, _home = host()
    program = tmp_path / "fails.py"
    program.write_text("import sys\nprint('bye', flush=True)\nsys.exit(3)\n")
    bridge = lamp_bridge(fast=True)
    SimApps(bridge, programs_by=path)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            done = conn.deploy(program)
            until(lambda: "exited with code 3" in logs(conn, done["name"]))
            assert "bye" in logs(conn, done["name"])
    finally:
        bridge.close()


def test_the_host_takes_no_other_user(host, tmp_path):
    path, _process, _home = host(allowed=os.getuid() + 1)
    program = tmp_path / "never.py"
    program.write_text("print('ran', flush=True)\n")
    bridge = lamp_bridge(fast=True)
    SimApps(bridge, programs_by=path)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            done = conn.deploy(program)
            said = logs(conn, done["name"])
            assert any("could not start" in line and f"only user {os.getuid() + 1}" in line for line in said), said
            assert "ran" not in said and conn.apps()[0]["state"] == "stopped"
    finally:
        bridge.close()


def test_no_host_is_a_program_that_could_not_start(tmp_path):
    program = tmp_path / "never.py"
    program.write_text("print('ran', flush=True)\n")
    bridge = lamp_bridge(fast=True)
    SimApps(bridge, programs_by=str(tmp_path / "nobody.sock"))
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            done = conn.deploy(program)
            assert any("could not start: the program host" in line for line in logs(conn, done["name"]))
    finally:
        bridge.close()


def test_the_simulator_ending_ends_its_programs_and_a_host_gone_hangs_nothing(host, tmp_path):
    path, process, _home = host()
    program = tmp_path / "forever.py"
    program.write_text("import os, time\nprint('pid', os.getpid(), flush=True)\nwhile True: time.sleep(1)\n")
    bridge = lamp_bridge(fast=True)
    SimApps(bridge, programs_by=path)
    with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
        done = conn.deploy(program)
        until(lambda: any(line.startswith("pid ") for line in logs(conn, done["name"])))
        pid = int(next(line for line in logs(conn, done["name"]) if line.startswith("pid ")).split()[1])
    began = time.monotonic()
    bridge.close()
    assert time.monotonic() - began < 10
    until(lambda: not alive(pid))  # the host ended its group once the simulator's connection closed

    # the host itself gone: the run ends, and a stop doesn't wait for it
    bridge = lamp_bridge(fast=True)
    SimApps(bridge, programs_by=path)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            done = conn.deploy(program)
            until(lambda: any(line.startswith("pid ") for line in logs(conn, done["name"])))
            pid = int(next(line for line in logs(conn, done["name"]) if line.startswith("pid ")).split()[1])
            process.send_signal(signal.SIGKILL)
            process.wait()
            until(lambda: any("ended by signal 9" in line for line in logs(conn, done["name"])))
            began = time.monotonic()
            conn.call("apps/stop", {"name": done["name"]})
            assert time.monotonic() - began < 10
            assert conn.apps()[0]["state"] == "stopped"
    finally:
        bridge.close()
        if alive(pid):  # a host killed leaves its program behind: nothing here may signal another user's
            os.kill(pid, signal.SIGKILL)


def test_pai_sim_programs_needs_a_socket(capsys):
    from pai import cli

    assert cli.main(["sim", "programs"]) != 0


def test_a_refusal_is_read_though_the_request_could_not_all_be_sent(host, tmp_path):
    # The host refuses this user and closes before reading the request. A request bigger than the
    # socket's buffer then can't all be sent (a broken pipe), and its answer is still the refusal:
    # the race macOS CI met in test_the_host_takes_no_other_user, made certain here.
    from pai.sim_programs import HostedProcess

    path, _process, _home = host(allowed=os.getuid() + 1)
    with pytest.raises(OSError, match=f"only user {os.getuid() + 1}"):
        HostedProcess(path, [sys.executable, "-c", "pass"], str(tmp_path), {"BIG": "x" * 4_000_000})
