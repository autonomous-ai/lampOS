"""The front page in a clean shell, using the installed CLI and library."""

import json
import os
import subprocess
import sys
from urllib.request import urlopen


def test_first_program(tmp_path):
    env = dict(os.environ, XDG_STATE_HOME=str(tmp_path), XDG_CONFIG_HOME=str(tmp_path))
    env.pop("ROBOT", None)
    env.pop("PYTHONPATH", None)

    def run(*args):
        print(*args, flush=True)
        result = subprocess.run(args, env=env, cwd=tmp_path, text=True, stdout=subprocess.PIPE, timeout=60)
        print(result.stdout, flush=True)
        result.check_returncode()
        return result.stdout.strip()

    try:
        run("pai", "sim", "--background")
        status = json.loads(run("pai", "--json", "sim", "status"))["running"]
        assert len(status) == 1 and status[0]["where"] == "background"
        # The runner has no desktop. Read the page and script a browser would open.
        page = run("pai", "mirror", "--no-open")
        assert page == "http://" + status[0]["robot"] + "/"
        with urlopen(page, timeout=10) as response:
            assert b"<title>Mirror</title>" in response.read()
        with urlopen(page + "assets/mirror.js", timeout=10) as response:
            assert response.read(1)
        run("pai", "say", "Hello, world")
        hello = run("pai", "hello")
        assert "it nodded." in hello
        if sys.platform == "win32":
            assert "$env:ROBOT = '" + status[0]["robot"] + "'" in hello
        first = tmp_path / "first.py"
        first.write_text('import pai\nrobot = pai.connect()\nrobot.say("Hello, world")\nrobot.gesture("nod")\n')
        run(sys.executable, str(first))
    finally:
        run("pai", "sim", "stop")
    assert json.loads(run("pai", "--json", "sim", "status"))["running"] == []
