"""Deploy (DESIGN, "Deploy"): the library's and pai's side against the fake bridge's apps/* services,
and a deployed program's own Python: only `lamp` and the vendored websockets, under python -I."""

from __future__ import annotations

import base64
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

import pytest
from conftest import STALL, FakeApps

import pai
from pai import cli

HERE = Path(__file__).resolve().parents[1]
SRC, VENDOR = HERE / "src", HERE / "vendor"
# The robot runs Python 3.11; this Mac has one. Elsewhere, whatever runs the tests.
LAMP_PYTHON = shutil.which("python3.11") or sys.executable


@pytest.fixture
def apps(bridge):
    return FakeApps(bridge)


def run_cli(capsys, *argv: str) -> tuple[int, str, str]:
    code = cli.main(list(argv))
    out, err = capsys.readouterr()
    return code, out, err


def program(folder: Path, **files: str) -> Path:
    folder.mkdir(parents=True, exist_ok=True)
    for name, text in files.items():
        (folder / name.replace("__", "/")).parent.mkdir(parents=True, exist_ok=True)
        (folder / name.replace("__", "/")).write_text(text)
    return folder


def test_deploy_sends_a_folders_files_then_starts_it(apps, conn, tmp_path):
    folder = program(tmp_path / "Desk Nudge", **{"main.py": "import helper\n", "helper.py": "x = 1\n", "data__words.txt": "hi\n"})
    (folder / ".secret").write_text("not sent")
    (folder / "__pycache__").mkdir()
    (folder / "__pycache__" / "helper.cpython-311.pyc").write_bytes(b"\0")
    (folder / "elsewhere.py").symlink_to(tmp_path / "outside.py")
    os.mkfifo(folder / "pipe")  # a pipe is no plain file: never opened to wait for a writer
    done = conn.deploy(folder)
    assert done["name"] == "desk-nudge" and done["entry"] == "main.py" and done["files"] == 3 and done["bytes"] == 23
    assert done["deployed"]["state"] == "running" and done["started"]["name"] == "desk-nudge"
    assert apps.files["desk-nudge"] == {"main.py": b"import helper\n", "helper.py": b"x = 1\n", "data/words.txt": b"hi\n"}
    assert apps.apps["desk-nudge"]["state"] == "running"


def test_deploy_holds_5_mib_on_the_bytes_read_not_a_size_said_before(apps, bridge, conn, tmp_path, monkeypatch):
    # The Reviewer's P2 on #9427 at 836d953: the cap summed stat() sizes, then read without one; a
    # file growing from 5 bytes past 5 MiB went through. Whatever stat says, the read holds it.
    folder = program(tmp_path / "grows", **{"main.py": "pass\n"})
    (folder / "data.bin").write_bytes(b"\0" * (5 * 1024 * 1024 - 4))  # 5 MiB and 1 with main.py
    stat_said = os.stat

    def small(path, *args, **kwargs):
        said = stat_said(path, *args, **kwargs)
        return os.stat_result((said.st_mode, *said[1:6], 5, *said[7:]))  # st_size: 5 bytes

    monkeypatch.setattr(os, "stat", small)
    with pytest.raises(ValueError, match="over 5 MiB"):
        conn.deploy(folder)
    (folder / "data.bin").write_bytes(b"\0" * (5 * 1024 * 1024 - 5))  # exactly 5 MiB in all
    assert conn.deploy(folder)["bytes"] == 5 * 1024 * 1024
    assert [service for service, _ in bridge.calls].count("apps/deploy") == 1


def test_lm_deploy_reads_each_file_once_and_sends_what_it_read(capsys, apps, bridge, tmp_path, monkeypatch):
    # The Reviewer's P2: pai deploy read the files to check them, then pai.deploy read them again.
    folder = program(tmp_path / "nudge", **{"main.py": "print('hi')\n", "words.txt": "hello\n"})
    reads = []
    read_plain = pai.client._read_plain

    def counted(file, room, *, follow):
        reads.append(Path(file).name)
        return read_plain(file, room, follow=follow)

    monkeypatch.setattr(pai.client, "_read_plain", counted)
    code, out, _ = run_cli(capsys, "deploy", str(folder), "--robot", f"127.0.0.1:{bridge.port}")
    assert code == 0 and out.startswith("deployed nudge: 2 files, 18 bytes, runs main.py\n")
    assert sorted(reads) == ["main.py", "words.txt"]
    assert apps.files["nudge"] == {"main.py": b"print('hi')\n", "words.txt": b"hello\n"}


def test_deploys_timeout_is_each_answers_from_when_the_files_have_gone_out(apps, bridge, conn, tmp_path, monkeypatch):
    # The Reviewer's P3: say the budget, and keep it. Each of the two answers has the whole
    # timeout, from when the files have gone out; a slow upload doesn't spend it.
    from websockets.sync.client import ClientConnection

    folder = program(tmp_path / "nudge", **{"main.py": "pass\n", "words.txt": "w" * 64 * 1024})
    send = ClientConnection.send
    budget = 0.3 + STALL

    def slow_upload(self, message, *args, **kwargs):
        if isinstance(message, bytes) and b'"files"' in message:
            time.sleep(budget + 0.1)  # the files take longer to go out than the whole timeout
        return send(self, message, *args, **kwargs)

    monkeypatch.setattr(ClientConnection, "send", slow_upload)
    # Each answers in 0.1 s, within its own timeout; the deploy's as a bridge's that doesn't say it
    # started the program, so it is asked to start too (a bridge that does says so, and isn't).
    deploy, start = apps._deploy, apps._start
    taken_over(conn, "apps/deploy", bridge.add_service(
        "apps/deploy", lambda request: (time.sleep(0.1), deploy(request), {"name": request["name"], "deployed": True})[2]))
    taken_over(conn, "apps/start", bridge.add_service("apps/start", lambda request: (time.sleep(0.1), start(request))[1]))
    started = time.monotonic()
    assert conn.deploy(folder, timeout=budget)["started"]["state"] == "running"
    assert time.monotonic() - started >= budget + 0.25
    # An answer slower than its own timeout still fails. Held until the call has given up, not for
    # a set time: a sender woken late would find a timed answer already there.
    given_up = threading.Event()
    taken_over(conn, "apps/deploy", bridge.add_service(
        "apps/deploy", lambda request: (given_up.wait(10), deploy(request))[1]))
    try:
        with pytest.raises(pai.Timeout, match="apps/deploy did not answer within 0.05 s"):
            conn.deploy(folder, timeout=0.05)
    finally:
        given_up.set()


def test_deploy_a_file_runs_that_file(apps, conn, tmp_path):
    (tmp_path / "nudge.py").write_text("print('hi')\n")
    done = conn.deploy(tmp_path / "nudge.py", name="my-nudge")
    assert (done["name"], done["entry"]) == ("my-nudge", "nudge.py")
    assert apps.files["my-nudge"] == {"nudge.py": b"print('hi')\n"}


def test_deploy_refuses_before_sending_what_the_lamp_would_not_take(apps, bridge, conn, tmp_path):
    folder = program(tmp_path / "app", **{"run.py": "pass\n"})
    with pytest.raises(ValueError, match="'main.py' isn't among the program's files"):
        conn.deploy(folder)
    assert conn.deploy(folder, entry="run.py")["entry"] == "run.py"
    with pytest.raises(ValueError, match="1 to 32 of a-z, 0-9 and -"):
        conn.deploy(folder, name="Bad_Name", entry="run.py")
    (folder / "big.bin").write_bytes(b"\0" * (5 * 1024 * 1024))
    with pytest.raises(ValueError, match="5 MiB at most"):
        conn.deploy(folder, entry="run.py")
    with pytest.raises(FileNotFoundError):
        conn.deploy(tmp_path / "nowhere")
    assert [service for service, _ in bridge.calls].count("apps/deploy") == 1


def test_apps_logs_and_each_verb(apps, conn, tmp_path):
    (tmp_path / "nudge.py").write_text("print('hi')\n")
    conn.deploy(tmp_path / "nudge.py")
    (listed,) = conn.apps()
    assert {key: listed[key] for key in ("name", "state", "pid", "restarts", "last_exit")} == {
        "name": "nudge", "state": "running", "pid": 4242, "restarts": 0, "last_exit": None,
    }
    apps.say("nudge", "hello from the robot")
    # The lines kept so far, then the end, as docker logs gives them.
    assert [(line["stream"], line["line"]) for line in conn.logs("nudge")] == [
        ("bridge", "started, pid 4242"), ("stdout", "hello from the robot"),
    ]
    with conn.logs("nudge", follow=True, timeout=3) as lines:  # the same, then each new one
        assert [next(lines)["line"], next(lines)["line"]] == ["started, pid 4242", "hello from the robot"]
        apps.say("nudge", "and again", "stderr")
        assert {key: value for key, value in next(lines).items() if key != "ts"} == {"stream": "stderr", "line": "and again"}
    assert conn.stop_app("nudge")["state"] == "stopped" and conn.apps()[0]["last_exit"]["signal"] == 15
    assert conn.start_app("nudge")["state"] == "running"
    assert conn.remove_app("nudge") == {"name": "nudge", "removed": True} and conn.apps() == []
    with pytest.raises(pai.ServiceError, match="no app nudge is deployed"):
        conn.stop_app("nudge")
    with pytest.raises(pai.ServiceError, match="no app nudge is deployed"):
        conn.logs("nudge", follow=True)


def test_logs_following_never_loses_nor_repeats_a_line_said_as_it_asks(apps, bridge, conn, tmp_path):
    # Listening begins before the kept lines are asked for: a line said in between comes both
    # ways, and once.
    (tmp_path / "nudge.py").write_text("pass\n")
    conn.deploy(tmp_path / "nudge.py")
    keeps = apps._logs

    def said_while_asked(request):
        apps.say("nudge", "said as it was asked")
        return keeps(request)

    taken_over(conn, "apps/logs", bridge.add_service("apps/logs", said_while_asked))
    with conn.logs("nudge", follow=True, timeout=1) as lines:
        assert [next(lines)["line"], next(lines)["line"]] == ["started, pid 4242", "said as it was asked"]
        with pytest.raises(pai.Timeout):
            next(lines)


def test_following_gives_a_kept_line_once_though_its_own_copy_comes_late(apps, bridge, conn, tmp_path):
    # The Reviewer's P2 on #9427 at 349cfd1: the bridge keeps a line, then sends it; a line in the
    # kept history whose own copy came after the history's answer was given twice.
    (tmp_path / "nudge.py").write_text("pass\n")
    conn.deploy(tmp_path / "nudge.py")
    keeps = apps._logs

    def kept_then_sent(request):
        said = {"line": "said as it was asked", "stream": "stdout", "ts": time.time()}
        apps.kept["nudge"].append(said)  # kept now, sent a moment after the answer
        threading.Timer(0.2, lambda: bridge.emit("apps/nudge/log", said)).start()
        return keeps(request)

    taken_over(conn, "apps/logs", bridge.add_service("apps/logs", kept_then_sent))
    with conn.logs("nudge", follow=True, timeout=1) as lines:
        assert [next(lines)["line"], next(lines)["line"]] == ["started, pid 4242", "said as it was asked"]
        time.sleep(0.4)  # its own copy has come, and gone
        apps.say("nudge", "and then this")
        assert next(lines)["line"] == "and then this"
        with pytest.raises(pai.Timeout):
            next(lines)


def test_following_a_program_whose_channel_comes_late_loses_no_line(apps, bridge, conn, tmp_path):
    # The Reviewer's P2: with the program's channel not there yet, its history was asked for
    # before listening, and a line said in between was lost. Now: listening first, then asking.
    (tmp_path / "nudge.py").write_text("pass\n")
    conn.deploy(tmp_path / "nudge.py")
    bridge.remove_topic("apps/nudge/log")
    until(lambda: "apps/nudge/log" not in conn._channel_of)
    keeps, asked = apps._logs, []

    def channel_comes(request):
        asked.append(request)
        if len(asked) == 1:  # the channel comes a moment after the first answer, and a line before it

            def later() -> None:
                time.sleep(0.1)
                apps.say("nudge", "said in the gap")  # kept, and sent to nobody: nobody listens yet
                bridge.add_topic("apps/nudge/log", "json", kind="event")

            threading.Thread(target=later, daemon=True).start()
        return keeps(request)

    taken_over(conn, "apps/logs", bridge.add_service("apps/logs", channel_comes))
    with conn.logs("nudge", follow=True, timeout=1) as lines:
        assert [next(lines)["line"], next(lines)["line"]] == ["started, pid 4242", "said in the gap"]
    with pytest.raises(pai.ServiceError, match="no app other is deployed"):
        conn.logs("other", follow=True)  # no such program: said at once, not after a wait


def test_lm_deploy_and_start_say_a_program_that_isnt_running(capsys, bridge, tmp_path):
    # The Reviewer's P2 on #9427 at 349cfd1: a spawn that failed (state restarting, pid null,
    # last_exit {error}) printed "started main", exit 0. The bridge's answer is said as it is.
    apps = FakeApps(bridge, starts="fails")
    at = f"127.0.0.1:{bridge.port}"
    folder = program(tmp_path / "main", **{"main.py": "pass\n"})
    code, out, err = run_cli(capsys, "deploy", str(folder), "--robot", at)
    assert (code, out) == (1, "deployed main: 1 file, 5 bytes, runs main.py\n")
    assert err == (
        "pai: the robot couldn't start main: No such file or directory (os error 2); "
        "the bridge will start it again; see pai logs main; pai stop main stops it while you fix and redeploy\n"
    )
    code, out, err = run_cli(capsys, "start", "main", "--robot", at)
    assert (code, out) == (1, "") and err.startswith("pai: the robot couldn't start main: No such file")
    code, out, _ = run_cli(capsys, "logs", "main", "--robot", at)  # each try to start it, as the bridge said it
    assert code == 0 and out.splitlines()[:2] == ["[bridge] could not start: No such file or directory (os error 2)", "[bridge] restarting in 1 s"]
    apps.starts = "exits"  # one that starts, and ends with code 3 at once
    code, out, err = run_cli(capsys, "deploy", str(folder), "--json", "--robot", at)
    lines = [json.loads(line) for line in out.splitlines()]
    assert code == 1 and lines[0]["started"]["state"] == "restarting" and lines[1]["exit"] == 1
    assert re.fullmatch(r"pai: main exited as it started \(code 3, \d s ago\); the bridge will start it again; see pai logs main; pai stop main stops it while you fix and redeploy\n", err)
    apps.starts = "runs"
    apps.apps["main"]["state"] = "stopped"
    assert run_cli(capsys, "start", "main", "--robot", at) == (0, "started main\n", "")


def test_a_bridge_before_apps_logs_still_follows(bridge, conn, tmp_path):
    apps = FakeApps(bridge, keeps_lines=False)
    (tmp_path / "nudge.py").write_text("pass\n")
    conn.deploy(tmp_path / "nudge.py")
    with pytest.raises(pai.UnknownService, match="keeps no lines of its programs"):
        conn.logs("nudge")
    with conn.logs("nudge", follow=True, timeout=3) as lines:
        bridge.wait_for(lambda: "apps/nudge/log" in bridge.subscribed())
        apps.say("nudge", "from now on")
        assert next(lines)["line"] == "from now on"


def test_lm_deploy_apps_logs_and_the_verbs(capsys, apps, bridge, tmp_path, monkeypatch):
    at = f"127.0.0.1:{bridge.port}"
    folder = program(tmp_path / "nudge", **{"main.py": "print('hi')\n"})
    code, out, _ = run_cli(capsys, "deploy", str(folder), "--robot", at)
    assert (code, out) == (0, "deployed nudge: 1 file, 12 bytes, runs main.py\nstarted nudge; pai logs nudge -f shows what it says\n")
    monkeypatch.setattr(cli, "_now", lambda: apps.apps["nudge"]["started"] + 14.6)
    code, out, _ = run_cli(capsys, "apps", "--robot", at)
    assert code == 0 and columns(out) == [
        ["name", "state", "pid", "restarts", "last exit"],
        ["nudge", "running 14 s", "4242", "0"],
    ]
    apps.say("nudge", "hi")
    apps.say("nudge", "oops", "stderr")
    code, out, _ = run_cli(capsys, "logs", "nudge", "--robot", at)  # what it said so far, then the end
    assert (code, out) == (0, "[bridge] started, pid 4242\nhi\n[stderr] oops\n")
    apps_said = threading_say(apps, "nudge", ["hello", "again"])
    code, out, _ = run_cli(capsys, "logs", "nudge", "--seconds", "1", "--robot", at)
    apps_said.join(2)
    assert (code, out) == (0, "[bridge] started, pid 4242\nhi\n[stderr] oops\nhello\nagain\n")
    assert run_cli(capsys, "stop", "nudge", "--robot", at) == (0, "stopped nudge\n", "")
    stopped = apps.apps["nudge"]["last_exit"]["at"]
    monkeypatch.setattr(cli, "_now", lambda: stopped + 3.2)
    code, out, _ = run_cli(capsys, "apps", "--robot", at)
    assert columns(out)[1] == ["nudge", "stopped", "0", "SIGTERM, 3 s ago"]
    assert run_cli(capsys, "start", "nudge", "--robot", at) == (0, "started nudge\n", "")
    assert run_cli(capsys, "rm", "nudge", "--robot", at) == (0, "removed nudge\n", "")
    code, _, err = run_cli(capsys, "rm", "nudge", "--robot", at)
    assert (code, err) == (1, "pai: apps/remove failed: no app nudge is deployed; run pai apps for deployed names, or pai deploy PATH to install it\n")
    code, _, err = run_cli(capsys, "logs", "nudge", "--robot", at)
    assert (code, err) == (1, "pai: apps/logs failed: no app nudge is deployed; run pai apps for deployed names, or pai deploy PATH to install it\n")
    code, _, err = run_cli(capsys, "deploy", str(tmp_path / "nowhere"), "--robot", at)
    assert code == 2 and "no file or folder" in err


def test_lm_apps_says_how_each_program_last_ended():
    now = 1_796_224_300.0
    assert cli._last_exit({"code": 3, "signal": None, "at": now - 61}, now) == "code 3, 61 s ago"
    assert cli._last_exit({"code": None, "signal": 9, "at": now - 600}, now) == "SIGKILL, 10 min ago"
    assert cli._last_exit({"code": None, "signal": 64, "at": now}, now) == "signal 64, 0 s ago"
    assert cli._last_exit({"error": "No such file or directory", "at": now - 7200}, now) == "could not start: No such file or directory, 2 h ago"
    assert cli._last_exit(None, now) == ""
    assert cli._app_state({"state": "running", "started": now + 2}, now) == "running 0 s"  # its clock ahead
    assert cli._app_state({"state": "restarting", "started": now - 5}, now) == "restarting"


def columns(table: str) -> list[list[str]]:
    """A table pai printed, its cells taken apart where two spaces or more part them."""
    return [re.split(r"\s{2,}", line.strip()) for line in table.splitlines()]


def threading_say(apps: FakeApps, name: str, lines: list[str]):
    import threading
    import time

    def say() -> None:
        apps.bridge.wait_for(lambda: f"apps/{name}/log" in apps.bridge.subscribed())
        for line in lines:
            apps.say(name, line)
            time.sleep(0.05)

    thread = threading.Thread(target=say, daemon=True)
    thread.start()
    return thread


def test_publish_keeps_the_bus_topic_rule(conn):
    # The Reviewer's P2 on #9427 at 9078: pai pub said "published" for invalid//topic.
    for bad in ("invalid//topic", "Room/state", "a-b", "a/latest", "/mic2", "x" * 97, "a/0b", "café"):
        with pytest.raises(ValueError, match="is not a topic: tokens of"):
            conn.publish(bad, {"n": 1})
    conn.publish("my/hello_2", {"n": 1})


def test_lm_pub_says_sent_and_a_refusal_fails(capsys, bridge):
    at = f"127.0.0.1:{bridge.port}"
    code, out, err = run_cli(capsys, "pub", "my/hello", '{"n": 1}', "--robot", at)
    assert (code, out) == (0, "sent on my/hello\n") and err.startswith("pai: my/hello is new")  # a later listener misses it
    code, out, err = run_cli(capsys, "pub", "invalid//topic", '{"n": 1}', "--robot", at)
    assert (code, out) == (2, "") and 'topic "invalid//topic" is not a topic' in err
    bridge.refused_topics["my/refused"] = 'topic "my/refused" is declared by another program'
    code, out, err = run_cli(capsys, "pub", "my/refused", '{"n": 1}', "--robot", at)
    assert (code, out) == (1, "")
    assert err == 'pai: the bridge refused it: my/refused: topic "my/refused" is declared by another program\n'


def test_lm_pub_fails_when_its_message_never_goes_out(capsys, bridge, monkeypatch):
    # The Reviewer's P2 on #9427 at 836d953: a send that failed before writing was swallowed, and
    # pai pub said "sent on review/send" with exit 0. Now the connection ends, saying why.
    from websockets.sync.client import ClientConnection

    send = ClientConnection.send

    def no_data(self, message, *args, **kwargs):
        if isinstance(message, bytes):  # the advertise (text) goes out; the message (binary) can't
            raise OSError(32, "Broken pipe")
        return send(self, message, *args, **kwargs)

    monkeypatch.setattr(ClientConnection, "send", no_data)
    at = f"127.0.0.1:{bridge.port}"
    code, out, err = run_cli(capsys, "pub", "review/send", '{"n": 1}', "--robot", at)
    assert (code, out) == (3, "")
    assert err == f"pai: the connection to ws://{at} failed as a message went out: [Errno 32] Broken pipe\n"
    assert bridge.published == []


def test_a_message_that_cant_go_out_ends_the_connection_saying_why(bridge, conn, monkeypatch):
    send = conn._ws.send

    def no_data(message, *args, **kwargs):
        if isinstance(message, bytes):
            raise OSError(32, "Broken pipe")
        return send(message, *args, **kwargs)

    monkeypatch.setattr(conn._ws, "send", no_data)
    number = conn._publish("review/send", {"n": 1})
    with pytest.raises(pai.NotConnected, match=r"failed as a message went out: \[Errno 32\] Broken pipe"):
        conn._went_out(number, 3)
    until(lambda: conn.closed)
    with pytest.raises(pai.NotConnected, match="Broken pipe"):
        conn.publish("review/send", {"n": 2})
    with pytest.raises(pai.NotConnected, match="Broken pipe"):
        conn.call("voice/say", {"text": "Hi"})
    assert bridge.published == []


def taken_over(conn, service: str, service_id: int) -> None:
    """Wait until the connection calls the service the fake bridge put in another's place."""
    until(lambda: conn._service_of.get(service) == service_id)


def until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.01)


def test_python_I_ignores_PYTHONPATH_so_a_launcher_puts_lamp_on_sys_path():
    # DESIGN's `python3 -I <entry>` with PYTHONPATH can't import pai: -I ignores PYTHON* variables
    # (and leaves the app's own folder off sys.path). The bridge must put the paths in sys.path.
    # Without site-packages (-S), so a physical-ai-sdk installed beside this Python changes nothing (the
    # RC2 auditor: it failed wherever the venv had one); PYTHONPATH alone finds it without -I.
    env = {**os.environ, "PYTHONPATH": f"{SRC}{os.pathsep}{VENDOR}"}
    found = subprocess.run([LAMP_PYTHON, "-S", "-c", "import pai"], env=env, capture_output=True, text=True)
    assert found.returncode == 0, found.stderr
    tried = subprocess.run([LAMP_PYTHON, "-I", "-S", "-c", "import pai"], env=env, capture_output=True, text=True)
    assert tried.returncode != 0 and "No module named 'pai'" in tried.stderr


def test_lamp_imports_with_only_its_source_and_the_vendored_websockets():
    # Under -I -S: no PYTHON* variables, no site-packages at all; only the two folders.
    code = (
        f"import sys; sys.path[:0] = [{str(SRC)!r}, {str(VENDOR)!r}]; import pai, websockets; "
        "print(pai.__version__, websockets.__version__, websockets.__file__)"
    )
    ran = subprocess.run([LAMP_PYTHON, "-I", "-S", "-c", code], capture_output=True, text=True, timeout=60)
    assert ran.returncode == 0, ran.stderr
    version, sockets, where = ran.stdout.split()
    assert version == pai.__version__ and sockets.startswith("15.") and where.startswith(str(VENDOR))


def test_a_deployed_program_needs_no_host_and_reaches_its_lamp(bridge, tmp_path):
    # As the bridge runs a program: its own folder, lamp and the vendored websockets first on
    # sys.path, under -I, its folder the cwd, and ROBOT naming the robot it runs on.
    folder = program(tmp_path / "hello", **{
        "main.py": "import pai\nimport words\npai.connect()\nprint(pai.call('voice/say', {'text': words.HELLO}))\npai.close()\n",
        "words.py": "HELLO = 'Hello from the robot'\n",
    })
    launcher = (
        "import runpy, sys; "
        f"sys.path[:0] = [{str(folder)!r}, {str(SRC)!r}, {str(VENDOR)!r}]; "
        "runpy.run_path('main.py', run_name='__main__')"
    )
    env = {"ROBOT": f"127.0.0.1:{bridge.port}", "PATH": os.environ.get("PATH", "")}
    ran = subprocess.run([LAMP_PYTHON, "-I", "-S", "-c", launcher], cwd=folder, env=env, capture_output=True, text=True, timeout=60)
    assert ran.returncode == 0, ran.stderr
    assert ran.stdout == "{'outcome': 'spoken'}\n"
    assert bridge.calls == [("voice/say", {"text": "Hello from the robot"})]


def test_deploy_from_the_module_uses_the_default_connection(apps, bridge, tmp_path):
    (tmp_path / "nudge.py").write_text("pass\n")
    pai.connect("127.0.0.1", bridge.port)
    assert pai.deploy(tmp_path / "nudge.py")["started"]["state"] == "running"
    assert [each["name"] for each in pai.apps()] == ["nudge"]
    request = next(request for service, request in bridge.calls if service == "apps/deploy")
    assert json.loads(json.dumps(request)) == {"name": "nudge", "entry": "nudge.py", "files": {"nudge.py": base64.b64encode(b"pass\n").decode()}}


def test_deploy_asks_for_restart_always_only_when_told(apps, bridge, conn, tmp_path):
    # #9447 (first/kit-deploy at bc96d910ed): the bridge starts a program again only after a
    # failure, an exit 0 being the program done, unless it was deployed with restart "always".
    # Only "always" is ever sent: a bridge before it ignores the field and restarts every program.
    (tmp_path / "hello.py").write_text("print('hi')\n")
    conn.deploy(tmp_path / "hello.py")
    pai.connect("127.0.0.1", bridge.port)
    pai.deploy(tmp_path / "hello.py", always=True)  # the module's, on its default lamp
    sent = [request for service, request in bridge.calls if service == "apps/deploy"]
    assert "restart" not in sent[0] and sent[1]["restart"] == "always"


def test_a_program_that_exits_0_is_finished_unless_deployed_always(apps, conn, tmp_path):
    # The RC1 developer's run (3 Dec): a program that asked, spoke and exited 0 was started again
    # for ever. Finished now, and started again only when asked.
    apps.starts = "finishes"
    (tmp_path / "hello.py").write_text("print('done for today')\n")
    done = conn.deploy(tmp_path / "hello.py")
    assert done["started"]["state"] == "finished" and done["started"]["last_exit"]["code"] == 0
    assert [app["state"] for app in conn.apps()] == ["finished"]
    assert conn.start_app("hello")["state"] == "finished"  # started again, it does its work and ends
    again = conn.deploy(tmp_path / "hello.py", always=True)
    assert again["started"]["state"] == "restarting" and again["started"]["last_exit"]["code"] == 0


def test_lm_deploy_start_and_apps_say_a_finished_program_is_done(capsys, bridge, tmp_path, monkeypatch):
    apps = FakeApps(bridge)
    at = f"127.0.0.1:{bridge.port}"
    assert run_cli(capsys, "deploy", str(program(tmp_path / "nudge", **{"main.py": "print('hi')\n"})), "--robot", at)[0] == 0
    apps.starts = "finishes"
    (tmp_path / "hello.py").write_text("print('done')\n")
    assert run_cli(capsys, "deploy", str(tmp_path / "hello.py"), "--robot", at) == (0, (
        "deployed hello: 1 file, 14 bytes, runs hello.py\n"
        "started hello, and it has finished already (exit 0); pai logs hello shows what it said\n"
    ), "")
    apps.apps["nudge"]["started"] = 1_796_224_000.0
    apps.apps["hello"]["last_exit"]["at"] = 1_796_224_009.4
    monkeypatch.setattr(cli, "_now", lambda: 1_796_224_014.6)
    assert run_cli(capsys, "apps", "--robot", at) == (0, (  # the new state in its column, the rest in theirs
        "name   state         pid   restarts  last exit\n"
        "nudge  running 14 s  4242  0\n"
        "hello  finished            0         code 0, 5 s ago\n"
    ), "")
    monkeypatch.setattr(cli, "_now", time.time)
    assert run_cli(capsys, "start", "hello", "--robot", at) == (0, "started hello, and it has finished already (exit 0)\n", "")
    code, out, _ = run_cli(capsys, "logs", "hello", "--robot", at)
    assert out.splitlines()[-2:] == ["[bridge] exited with code 0", "[bridge] finished (exit 0): not started again until apps/start"]
    # Deployed --always, an exit 0 starts it again: one that ends as it starts says so.
    code, out, err = run_cli(capsys, "deploy", "--always", str(tmp_path / "hello.py"), "--robot", at)
    assert code == 1 and re.fullmatch(r"pai: hello exited as it started \(code 0, \d s ago\); the bridge will start it again; see pai logs hello; pai stop hello stops it while you fix and redeploy\n", err)
    assert [request.get("restart") for service, request in bridge.calls if service == "apps/deploy"] == [None, None, "always"]


@pytest.mark.parametrize('command', ['deploy', 'start', 'stop', 'rm'])
def test_interrupted_app_command_says_to_check_before_retrying(capsys, bridge, tmp_path, monkeypatch, command):
    def interrupted(*args, **kwargs):
        raise KeyboardInterrupt
    monkeypatch.setattr(pai.Lamp, '_ask', interrupted)
    path = tmp_path / 'hello.py'
    path.write_text('pass\n')
    target = str(path) if command == 'deploy' else 'hello'
    code, out, err = run_cli(capsys, command, target, '--robot', f'127.0.0.1:{bridge.port}', '--json')
    assert code == 130 and json.loads(out)['exit'] == 130
    assert 'run pai apps before retrying' in err
    assert 'pai stop NAME stops it' in err


def test_apps_explains_how_to_stop_a_crash_loop(capsys, bridge, tmp_path):
    FakeApps(bridge, starts='exits')
    at = f'127.0.0.1:{bridge.port}'
    path = tmp_path / 'crash.py'
    path.write_text('raise SystemExit(3)\n')
    run_cli(capsys, 'deploy', str(path), '--robot', at)
    code, out, err = run_cli(capsys, 'apps', '--robot', at)
    assert code == 0 and 'restarting' in out
    assert 'pai logs crash to see why' in err
    assert 'pai stop crash stops restarts while you fix and redeploy' in err


@pytest.mark.parametrize('state', ['stopping', 'running'])
def test_lm_stop_does_not_claim_success_while_the_process_is_alive(capsys, bridge, state):
    bridge.add_service('apps/stop', lambda request: {'name': 'loop', 'state': state, 'pid': 1234})
    code, out, err = run_cli(capsys, 'stop', 'loop', '--robot', f'127.0.0.1:{bridge.port}')
    assert (code, out) == (1, '')
    assert f"loop isn't stopped yet: it is {state}" in err
    assert 'run pai apps to check again, and pai logs loop to see why' in err


def test_an_apps_folder_is_said_to_be_an_app(tmp_path):
    app = tmp_path / "my-app"
    (app / "src").mkdir(parents=True)
    (app / "app.json").write_text("{}")
    (app / "src" / "my_app.py").write_text("")
    with pytest.raises(ValueError, match="is an app's folder .* lamp app push"):
        pai.client.app_files(app)
    # Its code alone, named, is still a program's folder.
    assert pai.client.app_files(app / "src", "my_app.py")[1] == "my_app.py"
    # app.json without src/ is a program's own file: the missing entry is what's said.
    (tmp_path / "program").mkdir()
    (tmp_path / "program" / "app.json").write_text("{}")
    with pytest.raises(ValueError, match="'main.py' isn't among the program's files"):
        pai.client.app_files(tmp_path / "program")


def test_deploying_an_apps_folder_says_the_simulator_runs_no_apps_and_sends_nothing(capsys, apps, bridge, tmp_path):
    app = program(tmp_path / "my-app", **{"app.json": "{}", "src__my_app.py": "print('hi')\n"})
    code, out, err = run_cli(capsys, "--robot", f"127.0.0.1:{bridge.port}", "deploy", str(app))
    assert code != 0 and out == ""
    assert err.count("\n") == 1, err
    assert "runs no apps" in err and "lamp app push" in err and "FakeLamp" in err
    assert "my-app" not in apps.files


def test_a_program_is_named_with_an_underscore_or_a_dash_alike(apps, bridge, conn, tmp_path):
    # pai deploy build_light.py makes build-light; pai logs build_light finds it all the same.
    (tmp_path / "build_light.py").write_text("pass\n")
    assert conn.deploy(tmp_path / "build_light.py")["name"] == "build-light"
    for typed in ("build_light", "build-light", "Build_Light"):
        with conn.logs(typed) as lines:
            assert next(lines)["line"] == "started, pid 4242", typed
    conn.stop_app("build_light")
    conn.remove_app("build_light")
