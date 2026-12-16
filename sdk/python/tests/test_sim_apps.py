"""pai deploy on the simulated robot: its apps/* services as lamp-bridge gives them
(sdk/bridge/src/apps.rs), each program run for real on this computer, ROBOT the simulated robot's."""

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

import pai
import pai.testing
from pai import cli
from pai.testing import SimApps, lamp_bridge
from conftest import STALL

SRC = Path(pai.__file__).resolve().parents[1]

HELLO = """import time
import pai

with pai.connect():
    print(pai.say("Hello from the robot"))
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
        sim = subprocess.Popen([sys.executable, "-m", "pai", "sim", "--fast"],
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
    # The start page: "No robot yet? Run pai sim, then deploy to it the same way."
    hello = tmp_path / "hello.py"
    hello.write_text(HELLO)
    with simulated_lamp() as (sim, at):
        assert cli.main(["deploy", str(hello), "--robot", at]) == 0
        assert capsys.readouterr().out.startswith("deployed hello: 1 file, ")

        def logs() -> list[str]:
            assert cli.main(["logs", "hello", "--robot", at]) == 0
            return capsys.readouterr().out.splitlines()

        until(lambda: "[bridge] finished (exit 0): not started again until apps/start" in logs())
        said = logs()
        assert said[0] == "[bridge] deployed" and said[1].startswith("[bridge] started, pid ")
        assert "{'outcome': 'spoken'}" in said and "[bridge] exited with code 0" in said
        assert cli.main(["apps", "--robot", at]) == 0
        listed = capsys.readouterr().out.splitlines()
        assert listed[0].split() == ["name", "state", "pid", "restarts", "last", "exit"]
        assert listed[1].split()[:2] == ["hello", "finished"]


def test_a_program_on_the_simulated_lamp_ends_with_it(tmp_path, capsys):
    loop = tmp_path / "loop.py"
    loop.write_text("import time\nprint('on', flush=True)\nwhile True:\n    time.sleep(0.1)\n")
    with simulated_lamp() as (sim, at):
        assert cli.main(["deploy", str(loop), "--robot", at]) == 0
        capsys.readouterr()
        with pai.connect(at) as conn:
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
    monkeypatch.setattr(pai.testing, "APP_FIRST_WAIT", 0.1)
    bridge = lamp_bridge(fast=True)
    SimApps(bridge)
    files = lambda text: {"main.py": base64.b64encode(text.encode()).decode()}  # noqa: E731
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            for request, why in (
                ({"name": "Bad_Name", "entry": "main.py", "files": files("pass")}, "name is 1 to 32 of a-z, 0-9 and -"),
                ({"name": "ok", "entry": "../main.py", "files": files("pass")}, "entry is a relative path of the app's files"),
                ({"name": "ok", "entry": "other.py", "files": files("pass")}, "the entry other.py is not among the files"),
                ({"name": "ok", "entry": "main.py", "files": files("pass"), "restart": "never"}, 'restart is "always" or "on-failure"'),
                ({"name": "ok", "entry": "main.py", "files": {"main.py": base64.b64encode(b"#" * (5 * 1024 * 1024 + 1)).decode()}},
                 "the files are over 5242880 bytes"),
            ):
                with pytest.raises(pai.ServiceError, match=re.escape(why)):
                    conn.call("apps/deploy", request)
            # One that fails is started again, after 1 s on a robot (here 0.1 s), doubling.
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



def test_a_program_deployed_runs_once_however_soon_it_ends(tmp_path):
    # The guide's own pai deploy hello.py: the bridge starts a program as it deploys it, and
    # pai.deploy then asked apps/start, which started again one that had already finished.
    bridge = lamp_bridge(fast=True)
    SimApps(bridge)
    once = tmp_path / "once.py"
    once.write_text(
        "import os, pai\n"
        "assert os.environ['PAI_APP'] == os.environ['LAMP_APP'] == pai.deployed()\n"
        "print(pai.deployed(), flush=True)\n"
    )
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            done = conn.deploy(once)
            until(lambda: conn.apps()[0]["state"] == "finished")
            time.sleep(0.5)  # a second run, if there were one, has had its time
            lines = [each["line"] for each in conn.call("apps/logs", {"name": "once"})["lines"]]
    finally:
        bridge.close()
    assert [line for line in lines if line.startswith("started, pid")] and lines.count("once") == 1, lines
    assert sum(line.startswith("started, pid") for line in lines) == 1
    assert "apps/start" not in [service for service, _ in bridge.calls]
    assert done["started"] == done["deployed"]  # the deploy's own answer: it started it


def test_a_bridge_that_doesnt_start_on_deploy_is_asked_to(tmp_path, monkeypatch):
    # Its answer says nothing of a start (no state, no time it started): apps/start, as before.
    bridge = lamp_bridge(fast=True)
    bridge.add_service("apps/deploy", lambda request: {"name": request["name"], "deployed": True})
    bridge.add_service("apps/start", lambda request: {"name": request["name"], "state": "running", "pid": 7,
                                                       "started": time.time(), "restarts": 0, "last_exit": None})
    program = tmp_path / "older.py"
    program.write_text("print('hi')\n")
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
            done = conn.deploy(program)
    finally:
        bridge.close()
    assert [service for service, _ in bridge.calls] == ["apps/deploy", "apps/start"]
    assert done["started"]["state"] == "running"


def test_a_program_on_the_simulated_lamp_hears_the_first_clap_published(capsys):
    """The Mac 3 builder, 3 Dec: its clap program, listening first, lost the first clap pai pub sent:
    pai sim had no ears/sudden until that publish made it."""
    clap = '{"peak_db": -20, "floor_db": -60, "loud_ms": 90, "short": true, "ago_ms": 0}'
    with simulated_lamp() as (_, at), pai.connect(at) as desk:
        assert "ears/sudden" in [each["topic"] for each in desk.topics()]
        heard = desk.listen("ears/sudden", timeout=5)
        time.sleep(0.3)  # listening before the clap
        assert cli.main(["pub", "ears/sudden", clap, "--robot", at]) == 0
        assert next(iter(heard))["short"] is True
    assert "is new" not in capsys.readouterr().err


def test_see_you_on_the_simulated_lamp_hears_the_first_leave(capsys):
    """A guide drive, 3 Dec: See you, listening first, lost the first room/stood_up pai pub sent."""
    leave = '{"sitting_s": 3000, "side": "right"}'
    with simulated_lamp() as (_, at), pai.connect(at) as desk:
        heard = desk.listen("room/stood_up", timeout=5)
        time.sleep(0.3)  # listening before the leave
        assert cli.main(["pub", "room/stood_up", leave, "--robot", at]) == 0
        assert next(iter(heard))["sitting_s"] == 3000
    assert "is new" not in capsys.readouterr().err


def test_lm_mirror_finds_a_page_on_the_simulated_lamp(tmp_path, capsys):
    """The Mac 3 builder, 3 Dec: pai mirror on pai sim opened "not here", a 404. It serves the kit's
    own Mirror (0.1.50), or a page saying why not; given a Mirror build, it serves that as the
    bridge does."""
    from urllib.request import urlopen

    with simulated_lamp() as (_, at):
        assert cli.main(["mirror", "--no-open", "--robot", at]) == 0
        page = urlopen(capsys.readouterr().out.strip(), timeout=5).read().decode()
        assert page == (pai.testing.mirror_pages() / "index.html").read_text()  # Mirror, in 3D
    bridge = lamp_bridge()
    bridge.front_page = cli._SIM_PAGE  # an install with no Mirror: why not, and what to do
    try:
        page = urlopen(f"http://127.0.0.1:{bridge.port}/", timeout=5).read().decode()
        assert "simulated robot" in page and "pai echo" in page and "--mirror" in page
    finally:
        bridge.close()
    (tmp_path / "assets").mkdir()
    (tmp_path / "index.html").write_text("<title>Mirror</title>")
    (tmp_path / "assets" / "mirror.js").write_text("let mirror")
    (tmp_path.parent / "secret").write_text("no")
    bridge = lamp_bridge()
    bridge.pages = tmp_path
    try:
        at = f"http://127.0.0.1:{bridge.port}"
        assert urlopen(f"{at}/?lamp=x", timeout=5).read() == b"<title>Mirror</title>"
        answer = urlopen(f"{at}/assets/mirror.js", timeout=5)
        assert answer.read() == b"let mirror" and "javascript" in answer.headers["Content-Type"]
        for gone in ("/nothing.js", "/../secret", "/%2e%2e/secret"):
            with pytest.raises(OSError, match="404"):
                urlopen(at + gone, timeout=5)
    finally:
        bridge.close()
    assert cli.main(["sim", "--mirror", str(tmp_path / "assets")]) == 2  # no index.html there
    assert "no Mirror build" in capsys.readouterr().err


def test_long_log_lines_are_read_in_bounded_chunks_without_losing_the_tail():
    import io
    from pai.testing import APP_LINE_BYTES

    class BoundedPipe(io.BytesIO):
        def readline(self, size=-1):
            assert 0 < size <= APP_LINE_BYTES, 'a newline-free log must not grow the read buffer'
            return super().readline(size)

    # A real newline-free pipe returns once the bounded read fills; this fixture checks both
    # the read limit and preservation of the part the old reader silently threw away.
    raw = b'x' * (APP_LINE_BYTES * 3 + 7) + b'END\nnext\r\n'
    pipe = BoundedPipe(raw)
    bridge = lamp_bridge(fast=True)
    apps = SimApps(bridge)
    said = []
    apps._say = lambda app, line, stream: said.append((stream, line))
    try:
        apps._read({}, pipe, 'stdout')
        assert pipe.closed
        assert all(stream == 'stdout' for stream, _ in said)
        assert [len(line) for _, line in said] == [APP_LINE_BYTES] * 3 + [10, 4]
        assert ''.join(line for _, line in said) == raw.replace(b'\r', b'').replace(b'\n', b'').decode()
    finally:
        bridge.close()


@pytest.mark.parametrize('action', ['redeploy', 'stop-start'])
def test_a_replaced_crashing_run_cannot_restart_the_new_run_early(tmp_path, monkeypatch, action):
    monkeypatch.setattr(pai.testing, 'APP_FIRST_WAIT', 0.3)
    path = tmp_path / 'crash.py'
    path.write_text('raise SystemExit(1)\n')
    bridge = lamp_bridge(fast=True)
    SimApps(bridge)
    try:
        with pai.connect(f'127.0.0.1:{bridge.port}') as conn:
            conn.deploy(path)
            until(lambda: conn.apps()[0]['state'] == 'restarting')
            # Keep the old 0.3 s timer alive while the new run waits a full second. The old
            # timer must not start that run early or create a second chain of restart timers.
            monkeypatch.setattr(pai.testing, 'APP_FIRST_WAIT', 1.0)
            if action == 'redeploy':
                conn.deploy(path)
            else:
                conn.stop_app('crash')
                conn.start_app('crash')
            until(lambda: conn.apps()[0]['state'] == 'restarting')
            time.sleep(0.5)
            assert conn.apps()[0]['restarts'] == 0
            until(lambda: conn.apps()[0]['restarts'] == 1)
            conn.stop_app('crash')
            assert conn.apps()[0]['state'] == 'stopped'
    finally:
        bridge.close()


@pytest.mark.parametrize('next_action', ['stop', 'start', 'remove'])
def test_sim_app_changes_wait_for_an_inflight_stop(tmp_path, monkeypatch, next_action):
    import threading
    from concurrent.futures import ThreadPoolExecutor

    monkeypatch.setattr(pai.testing, 'APP_END_WITHIN', 0.15)
    path = tmp_path / 'loop.py'
    path.write_text('import signal, time\nsignal.signal(signal.SIGTERM, signal.SIG_IGN)\n'
                    'print("ready", flush=True)\nwhile True: time.sleep(.01)\n')
    bridge = lamp_bridge(fast=True)
    apps = SimApps(bridge)
    ending, finish = threading.Event(), threading.Event()
    real_end = apps._end
    entered = []

    def held_end(app, *, wanted):
        entered.append(app)
        ending.set()
        assert finish.wait(3)
        return real_end(app, wanted=wanted)

    try:
        with pai.connect(f'127.0.0.1:{bridge.port}') as conn:
            conn.deploy(path)
            until(lambda: any(e['line'] == 'ready' for e in conn.logs('loop')))
        monkeypatch.setattr(apps, '_end', held_end)
        with ThreadPoolExecutor(2) as pool:
            stopped = pool.submit(apps._stop, {'name': 'loop'})
            assert ending.wait(2 + STALL)
            attempted = threading.Event()

            def change():
                attempted.set()
                return getattr(apps, '_' + next_action)({'name': 'loop'})

            next_result = pool.submit(change)
            try:
                assert attempted.wait(2 + STALL)
                time.sleep(.05)
                assert not next_result.done(), 'a second change must wait for the first stop'
                assert len(entered) == 1, 'a second stop must not overlap the first one'
            finally:
                finish.set()
            assert stopped.result(3)['state'] == 'stopped'
            after = next_result.result(3)
            if next_action == 'remove':
                assert after['removed'] and apps._apps == {}
            else:
                assert after['state'] == ('running' if next_action == 'start' else 'stopped')
                assert apps._apps['loop']['pid'] == after['pid']
    finally:
        finish.set()
        bridge.close()


# Tests' HOLD on #9519 (3 Dec, 12:21): a program's child that ignores SIGTERM outlived pai stop and the
# simulated robot's end, and the program's own exit, as its group was taken for ended once its leader
# was. The bridge ends all of a group however the app ends (apps.rs, end_group); so does pai sim.
CHILD = (
    "import os, signal, sys, time\n"
    "signal.signal(signal.SIGTERM, signal.SIG_IGN)\n"
    "with open(sys.argv[1], 'a') as proof:\n"
    "    proof.write(f'{os.getpid()}\\n')\n"
    "time.sleep(60)\n"
)


def family(proof: Path, then: str) -> str:
    """A program that starts a child which ignores SIGTERM, waits until the child is up, then `then`."""
    return (
        "import subprocess, sys, time\n"
        f"child = subprocess.Popen([sys.executable, '-c', {CHILD!r}, {str(proof)!r}])\n"
        f"while str(child.pid) not in open({str(proof)!r}).read().split():\n"
        "    time.sleep(0.01)\n"
        f"{then}\n"
    )


def children(proof: Path) -> list[int]:
    until(lambda: proof.read_text().split())
    return [int(pid) for pid in proof.read_text().split()]


def gone(pid: int) -> bool:
    """No process `pid` runs: none is left, or one ended and not yet reaped by whoever adopted it."""
    try:
        os.kill(pid, 0)
    except (ProcessLookupError, PermissionError):
        return True
    state = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    return not state or state.startswith("Z")


@pytest.mark.parametrize("ending", ["stop", "exit 0", "exit 1", "remove", "redeploy", "close"])
def test_all_of_a_programs_group_ends_with_it(tmp_path, monkeypatch, ending):
    monkeypatch.setattr(pai.testing, "APP_END_WITHIN", 0.3)  # SIGKILL 0.3 s after SIGTERM, here
    proof = tmp_path / "children"
    proof.write_text("")
    then = {"exit 0": "raise SystemExit(0)", "exit 1": "raise SystemExit(1)"}.get(ending, "time.sleep(60)")
    request = {"name": "family", "entry": "main.py", "files": {"main.py": base64.b64encode(family(proof, then).encode()).decode()}}
    bridge = lamp_bridge(fast=True)
    apps = SimApps(bridge)
    closed = False
    try:
        apps._deploy(request)
        [child] = children(proof)
        if ending == "stop":
            stopped = apps._stop({"name": "family"})
            assert (stopped["state"], stopped["pid"]) == ("stopped", None)
        elif ending == "exit 0":
            until(lambda: apps._list({})[0]["state"] == "finished")
        elif ending == "exit 1":  # started again 1 s later: its child ended before that
            until(lambda: apps._list({})[0]["state"] == "restarting")
        elif ending == "remove":
            assert apps._remove({"name": "family"}) == {"name": "family", "removed": True}
        elif ending == "redeploy":
            assert apps._deploy(request)["state"] == "running"
        else:
            bridge.close()
            closed = True
        assert gone(child), f"{ending}: its child outlived the program's end"
        if ending in ("exit 0", "exit 1"):
            lines = [each["line"] for each in apps._logs({"name": "family"})["lines"]]
            assert lines.count(f"exited with code {ending[-1]}") == 1, lines
    finally:
        if not closed:
            bridge.close()
        for pid in [int(pid) for pid in proof.read_text().split()]:
            if not gone(pid):
                os.kill(pid, signal.SIGKILL)


def test_a_group_some_of_which_outlives_sigkill_keeps_its_program_stopping(monkeypatch):
    # As the bridge's: never said stopped, nor started or removed, while any of its group is left.
    monkeypatch.setattr(pai.testing, "APP_END_WITHIN", 0.1)
    monkeypatch.setattr(pai.testing, "APP_GONE_WITHIN", 0.1)
    program = base64.b64encode(b"import time\nprint('on', flush=True)\ntime.sleep(60)\n").decode()
    bridge = lamp_bridge(fast=True)
    apps = SimApps(bridge)
    left = pai.testing._group_left
    try:
        pid = apps._deploy({"name": "stuck", "entry": "main.py", "files": {"main.py": program}})["pid"]
        monkeypatch.setattr(pai.testing, "_group_left", lambda group: True)  # as a process stuck in the kernel
        why = f"pid {pid}'s process group is not all ended after SIGKILL"
        with pytest.raises(RuntimeError, match=re.escape(f"stuck is not stopped: {why}")):
            apps._stop({"name": "stuck"})
        assert (apps._list({})[0]["state"], apps._list({})[0]["pid"]) == ("stopping", pid)
        with pytest.raises(RuntimeError, match=re.escape(f"stuck is not started: {why}; it starts once that has ended")):
            apps._start({"name": "stuck"})
        with pytest.raises(RuntimeError, match=re.escape(f"nothing was removed: stuck is not stopped: {why}")):
            apps._remove({"name": "stuck"})
        assert why in [each["line"] for each in apps._logs({"name": "stuck"})["lines"]]
        monkeypatch.setattr(pai.testing, "_group_left", left)  # it has ended
        stopped = apps._stop({"name": "stuck"})
        assert (stopped["state"], stopped["pid"]) == ("stopped", None)
    finally:
        monkeypatch.setattr(pai.testing, "_group_left", left)
        bridge.close()
