"""Deploy (DESIGN, "Deploy"): the library's and lm's side against the fake bridge's apps/* services,
and a deployed program's own Python: only `lamp` and the vendored websockets, under python -I."""

from __future__ import annotations

import base64
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest
from conftest import FakeApps

import lamp
from lamp import cli

HERE = Path(__file__).resolve().parents[1]
SRC, VENDOR = HERE / "src", HERE / "vendor"
# The lamp runs Python 3.11; this Mac has one. Elsewhere, whatever runs the tests.
LAMP_PYTHON = shutil.which("python3.11") or sys.executable


@pytest.fixture
def apps(bridge):
    return FakeApps(bridge)


def lm(capsys, *argv: str) -> tuple[int, str, str]:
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
    done = conn.deploy(folder)
    assert done["name"] == "desk-nudge" and done["entry"] == "main.py" and done["files"] == 3
    assert done["deployed"] == {"deployed": "desk-nudge", "files": 3} and done["started"] == {"started": "desk-nudge"}
    assert apps.files["desk-nudge"] == {"main.py": b"import helper\n", "helper.py": b"x = 1\n", "data/words.txt": b"hi\n"}
    assert apps.apps["desk-nudge"]["state"] == "running"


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
    assert conn.apps() == [{"name": "nudge", "state": "running", "pid": 4242, "started": "2026-12-02T22:00:00Z", "restarts": 0, "last_exit": None}]
    with conn.logs("nudge", timeout=3) as lines:
        apps.bridge.wait_for(lambda: "apps/nudge/log" in apps.bridge.subscribed())
        apps.say("nudge", "hello from the lamp")
        assert next(lines) == {"stream": "stdout", "line": "hello from the lamp"}
    assert conn.stop_app("nudge") == {"stopped": "nudge"} and conn.apps()[0]["state"] == "stopped"
    assert conn.start_app("nudge") == {"started": "nudge"}
    assert conn.remove_app("nudge") == {"removed": "nudge"} and conn.apps() == []
    with pytest.raises(lamp.ServiceError, match="no app named 'nudge'"):
        conn.stop_app("nudge")


def test_lm_deploy_apps_logs_and_the_verbs(capsys, apps, bridge, tmp_path):
    at = f"127.0.0.1:{bridge.port}"
    folder = program(tmp_path / "nudge", **{"main.py": "print('hi')\n"})
    code, out, _ = lm(capsys, "deploy", str(folder), "--lamp", at)
    assert (code, out) == (0, "deployed nudge: 1 file, 12 bytes, runs main.py\nstarted nudge; lm logs nudge -f shows what it says\n")
    code, out, _ = lm(capsys, "apps", "--lamp", at)
    assert code == 0 and out.splitlines() == [
        "name   state    pid   started               restarts  last_exit",
        "nudge  running  4242  2026-12-02T22:00:00Z  0",
    ]
    apps_said = threading_say(apps, "nudge", ["hello", "again"])
    code, out, _ = lm(capsys, "logs", "nudge", "--seconds", "1", "--lamp", at)
    apps_said.join(2)
    assert (code, out) == (0, "hello\nagain\n")
    assert lm(capsys, "stop", "nudge", "--lamp", at) == (0, "stopped nudge\n", "")
    assert lm(capsys, "start", "nudge", "--lamp", at) == (0, "started nudge\n", "")
    assert lm(capsys, "rm", "nudge", "--lamp", at) == (0, "removed nudge\n", "")
    code, _, err = lm(capsys, "rm", "nudge", "--lamp", at)
    assert (code, err) == (1, "lm: apps/remove failed: no app named 'nudge'\n")
    code, _, err = lm(capsys, "deploy", str(tmp_path / "nowhere"), "--lamp", at)
    assert code == 2 and "no file or folder" in err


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
    # The Reviewer's P2 on #9427 at 9078: lm pub said "published" for invalid//topic.
    for bad in ("invalid//topic", "Room/state", "a-b", "a/latest", "/mic2", "x" * 97, "a/0b", "café"):
        with pytest.raises(ValueError, match="is not a topic: tokens of"):
            conn.publish(bad, {"n": 1})
    conn.publish("my/hello_2", {"n": 1})


def test_lm_pub_says_sent_and_a_refusal_fails(capsys, bridge):
    at = f"127.0.0.1:{bridge.port}"
    assert lm(capsys, "pub", "my/hello", '{"n": 1}', "--lamp", at) == (0, "sent on my/hello\n", "")
    code, out, err = lm(capsys, "pub", "invalid//topic", '{"n": 1}', "--lamp", at)
    assert (code, out) == (2, "") and 'topic "invalid//topic" is not a topic' in err
    bridge.refused_topics["my/refused"] = 'topic "my/refused" is declared by another program'
    code, out, err = lm(capsys, "pub", "my/refused", '{"n": 1}', "--lamp", at)
    assert (code, out) == (1, "")
    assert err == 'lm: the bridge refused it: my/refused: topic "my/refused" is declared by another program\n'


def test_python_I_ignores_PYTHONPATH_so_a_launcher_puts_lamp_on_sys_path():
    # DESIGN's `python3 -I <entry>` with PYTHONPATH can't import lamp: -I ignores PYTHON* variables
    # (and leaves the app's own folder off sys.path). The bridge must put the paths in sys.path.
    env = {**os.environ, "PYTHONPATH": f"{SRC}{os.pathsep}{VENDOR}"}
    tried = subprocess.run([LAMP_PYTHON, "-I", "-c", "import lamp"], env=env, capture_output=True, text=True)
    assert tried.returncode != 0 and "No module named 'lamp'" in tried.stderr


def test_lamp_imports_with_only_its_source_and_the_vendored_websockets():
    # Under -I -S: no PYTHON* variables, no site-packages at all; only the two folders.
    code = (
        f"import sys; sys.path[:0] = [{str(SRC)!r}, {str(VENDOR)!r}]; import lamp, websockets; "
        "print(lamp.__version__, websockets.__version__, websockets.__file__)"
    )
    ran = subprocess.run([LAMP_PYTHON, "-I", "-S", "-c", code], capture_output=True, text=True, timeout=60)
    assert ran.returncode == 0, ran.stderr
    version, sockets, where = ran.stdout.split()
    assert version == lamp.__version__ and sockets.startswith("15.") and where.startswith(str(VENDOR))


def test_a_deployed_program_needs_no_host_and_reaches_its_lamp(bridge, tmp_path):
    # As the bridge runs a program: its own folder, lamp and the vendored websockets first on
    # sys.path, under -I, its folder the cwd, and LAMP naming the lamp it runs on.
    folder = program(tmp_path / "hello", **{
        "main.py": "import lamp\nimport words\nlamp.connect()\nprint(lamp.call('voice/say', {'text': words.HELLO}))\nlamp.close()\n",
        "words.py": "HELLO = 'Hello from the lamp'\n",
    })
    launcher = (
        "import runpy, sys; "
        f"sys.path[:0] = [{str(folder)!r}, {str(SRC)!r}, {str(VENDOR)!r}]; "
        "runpy.run_path('main.py', run_name='__main__')"
    )
    env = {"LAMP": f"127.0.0.1:{bridge.port}", "PATH": os.environ.get("PATH", "")}
    ran = subprocess.run([LAMP_PYTHON, "-I", "-S", "-c", launcher], cwd=folder, env=env, capture_output=True, text=True, timeout=60)
    assert ran.returncode == 0, ran.stderr
    assert ran.stdout == "{'outcome': 'spoken'}\n"
    assert bridge.calls == [("voice/say", {"text": "Hello from the lamp"})]


def test_deploy_from_the_module_uses_the_default_connection(apps, bridge, tmp_path):
    (tmp_path / "nudge.py").write_text("pass\n")
    lamp.connect("127.0.0.1", bridge.port)
    assert lamp.deploy(tmp_path / "nudge.py")["started"] == {"started": "nudge"}
    assert [each["name"] for each in lamp.apps()] == ["nudge"]
    request = next(request for service, request in bridge.calls if service == "apps/deploy")
    assert json.loads(json.dumps(request)) == {"name": "nudge", "entry": "nudge.py", "files": {"nudge.py": base64.b64encode(b"pass\n").decode()}}
