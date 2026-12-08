"""`lamp app run`: an app's folder or tar run on this computer against a fake lamp, with only what the lamp's own SDK
folder holds on the import path."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

pytestmark = pytest.mark.skipif(os.name == "nt", reason="an app's socket is a unix socket")

SPEAKS = """
import asyncio, os, sys
from lampos import Lamp

async def main():
    async with await Lamp.connect_app() as lamp:
        print("I am", lamp.app, os.path.basename(os.getcwd()), sys.argv[1:])
        await lamp.say("hello from the app")

asyncio.run(main())
"""

WAITS = """
import asyncio
from lampos import Lamp

async def main():
    async with await Lamp.connect_app() as lamp:
        got = asyncio.Event()
        lamp.on("app.trigger", lambda event: (print("triggered", event["trigger"]), got.set()))
        print("ready")
        await got.wait()
    exit(3)

asyncio.run(main())
"""


def folder(tmp_path: Path, code: str, **more) -> Path:
    app = tmp_path / "my-app"
    (app / "src").mkdir(parents=True)
    (app / "src" / "my_app.py").write_text(code)
    manifest = {"version": "1.0.0", "title": "My app", "runtime": {"name": "python3", "entry": "my_app"},
                "grants": ["speak"], "triggers": [], "min_build": 1, **more}
    (app / "app.json").write_text(json.dumps(manifest))
    return app


def lamp(*args: str, **options) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, "-m", "lampos.cli", *args], capture_output=True, text=True, timeout=60, **options)


def test_a_folder_and_its_tar_run_and_what_they_ask_is_printed(tmp_path):
    app = folder(tmp_path, SPEAKS)
    ran = lamp("app", "run", str(app), input="")
    assert ran.returncode == 0, ran.stderr
    assert "I am my-app data ['my-app']" in ran.stdout
    assert 'lamp: asked {"op": "say", "text": "hello from the app"' in ran.stderr
    assert "no sandbox" in ran.stderr and "nothing pip-installed" in ran.stderr
    tar = tmp_path / "my-app.tar"
    assert lamp("app", "pack", str(app), "-o", str(tar)).returncode == 0
    again = lamp("app", "run", str(tar), input="")
    assert again.returncode == 0, again.stderr
    assert "I am my-app" in again.stdout


def test_a_pip_installed_import_fails_here_as_it_would_on_the_lamp(tmp_path):
    # pytest is installed beside the SDK, and the lamp has no such package.
    ran = lamp("app", "run", str(folder(tmp_path, "import pytest\n")), input="")
    assert ran.returncode == 1
    assert "ModuleNotFoundError: No module named 'pytest'" in ran.stderr
    assert "my-app ended, exit 1" in ran.stderr


def test_a_typed_trigger_reaches_the_app_and_its_exit_is_the_commands(tmp_path):
    app = folder(tmp_path, WAITS, grants=["hear"], triggers=["start my lesson"])
    process = subprocess.Popen([sys.executable, "-m", "lampos.cli", "app", "run", str(app)],
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        assert process.stdout.readline().strip() == "ready"
        out, _ = process.communicate("please start my lesson now\n", timeout=60)
    finally:
        process.kill()
    assert "triggered start my lesson" in out
    assert process.returncode == 3


ROS = """
import lampos.ros as lamp

lamp.connect_app()
lamp.light("warm", 3, seconds=2, wait=False)
lamp.call("voice/say", {"text": "hi", "exact": True})
"""


def test_a_ros_style_apps_service_calls_are_printed_too(tmp_path):
    ran = lamp("app", "run", str(folder(tmp_path, ROS, grants=["bus", "speak", "light"])), input="")
    assert ran.returncode == 0, ran.stderr
    assert 'lamp: asked call voice/say {"text": "hi", "exact": true}' in ran.stderr
    assert 'lamp: asked publish light/request {"light": ' in ran.stderr


SENSES = """
import time
import lampos.ros as lamp

lamp.connect_app()
with lamp.listen("room/presence") as messages:
    print("ready", flush=True)
    for message in messages:
        if message.get("typed"):
            print("saw someone", message["someone"], flush=True)
            break
"""


def test_a_typed_topic_line_reaches_a_ros_style_app(tmp_path):
    app = folder(tmp_path, SENSES, grants=["bus", "look"])
    process = subprocess.Popen([sys.executable, "-m", "lampos.cli", "app", "run", str(app)],
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        assert process.stdout.readline().strip() == "ready"
        out, err = process.communicate('ears/level {"level_db": -20}\nroom/presence {"someone": true, "typed": true}\n', timeout=60)
    finally:
        process.kill()
    assert "saw someone True" in out
    assert "the lamp gives an app no topic 'ears/level'" in err
    assert process.returncode == 0


HEARS = """
import asyncio
from lampos import Lamp

async def main():
    async with await Lamp.connect_app() as lamp:
        got = asyncio.Event()
        lamp.on("person.arrived", lambda event: (print("arrived", event["count"]), got.set()))
        await lamp.subscribe(["person.arrived"])
        print("ready")
        await got.wait()

asyncio.run(main())
"""


def test_a_typed_event_line_reaches_an_app_that_subscribed(tmp_path):
    process = subprocess.Popen([sys.executable, "-m", "lampos.cli", "app", "run", str(folder(tmp_path, HEARS, grants=["look"]))],
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        assert process.stdout.readline().strip() == "ready"
        out, _ = process.communicate('person.arrived {"count": 2}\n', timeout=60)
    finally:
        process.kill()
    assert "arrived 2" in out


PRESENCE = """
import time
import lampos.ros as lamp

lamp.connect_app()
seen = []
with lamp.listen("room/presence") as messages:
    start = time.monotonic()
    for message in messages:
        seen.append(message["someone"])
        if time.monotonic() - start > 7:
            break
print("saw", len(seen) > 3, any(seen))
"""


def test_nobody_is_at_the_desk_until_a_line_says_so(tmp_path):
    # 7 s: past the fake's own 5 s coming and going, which `app run` leaves off.
    ran = lamp("app", "run", str(folder(tmp_path, PRESENCE, grants=["bus", "look"])), input="")
    assert ran.returncode == 0, ran.stderr
    assert "saw True False" in ran.stdout


def test_a_long_string_is_logged_as_its_length():
    from lampos.cli import _short

    assert _short({"data": "A" * 4000, "n": 1, "list": ["b" * 201]}) == {"data": "<4000 characters>", "n": 1, "list": ["<201 characters>"]}


def test_a_package_the_check_refuses_is_not_run(tmp_path):
    ran = lamp("app", "run", str(folder(tmp_path, SPEAKS, grants=["agent"])), input="")
    assert ran.returncode == 1
    assert "lamp: error:" in ran.stderr and "asked" not in ran.stderr
