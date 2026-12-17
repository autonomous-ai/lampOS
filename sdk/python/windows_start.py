"""The front page in a clean shell, using the installed CLI and library."""

import json
import os
from pathlib import Path
import re
import shutil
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
        assert hello.splitlines()[0] == "Saying hello to your virtual lamp... done"
        assert 'pai say "Hello, world"' in hello
        if sys.platform == "win32":
            assert "$env:ROBOT = '" + status[0]["robot"] + "'" in hello
        assert "stand-in answer" in run("pai", "fast", "Say good morning")
        assert "stand-in plan" in run("pai", "slow", "Plan my evening")

        # Exercise the actual examples, including the published npm version on the page.
        guide = (Path(__file__).resolve().parents[2] / "README.md").read_text(encoding="utf-8")
        examples = guide.split("## Write your first program", 1)[1].split("## ", 1)[0]
        first = tmp_path / "first.py"
        first.write_text(examples.split("```python\n", 1)[1].split("```", 1)[0], encoding="utf-8")
        run(sys.executable, str(first))

        package = re.search(r"^npm install (@autonomous-ai/physical-ai@[0-9a-z.-]+)$", examples, re.M)
        assert package
        npm = shutil.which("npm")
        assert npm
        run(npm, "install", "--ignore-scripts", "--no-audit", package[1])
        script = tmp_path / "first.mjs"
        script.write_text(examples.split("```js\n", 1)[1].split("```", 1)[0], encoding="utf-8")

        # Check explicit selection too. Network discovery still needs a real robot.
        env["ROBOT"] = status[0]["robot"]
        assert "the bridge answers" in run("pai", "doctor")
        run("node", str(script))

        # The checkout can also find a single simulator with no ROBOT set.
        del env["ROBOT"]
        local = tmp_path / "checkout"
        local.mkdir()
        (local / "package.json").write_text("{}")
        run(npm, "install", "--prefix", str(local), "--ignore-scripts", "--no-audit",
            str(Path(__file__).resolve().parents[1] / "js"))
        run("node", str(shutil.copy(script, local)))
    finally:
        run("pai", "sim", "stop")
    assert json.loads(run("pai", "--json", "sim", "status"))["running"] == []
