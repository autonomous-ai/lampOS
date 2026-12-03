"""lm deploy and lamp.deploy take this library along when the lamp's is older. Build 17853's bridge
carries 0.1.23, and a program using lamp.run, lamp.light or gesture failed when deployed there (3 Dec).
The bridge's bootstrap puts the program's folder on sys.path before the library it carries (apps.rs,
BOOT: sys.path[:0] = [app, lib]), so the program imports the library that came with it. Here on lm
sim's own apps (SimApps, the same bootstrap), behind a bridge that says which library it carries."""

from __future__ import annotations

import base64
import time
from pathlib import Path

import lamp
from lamp import cli
from lamp.testing import SimApps, lamp_bridge

# The library it runs with, and whether it came from the program's own folder.
PROGRAM = "import lamp, os\nprint(lamp.__version__, os.path.realpath(lamp.__file__).startswith(os.path.realpath('.')), flush=True)\n"
OLD = {"library": "lampos-kit", "library_version": "0.1.23"}


def until(ready, timeout: float = 10.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.05)


def run_on(metadata: dict, path: Path) -> tuple[dict, dict, list[str]]:
    """Deploy ``path`` to lm sim's apps behind a bridge saying ``metadata``: what came back, the files
    sent, and what the program said."""
    bridge = lamp_bridge(fast=True, metadata=metadata)
    SimApps(bridge)
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as conn:
            done = conn.deploy(path)
            until(lambda: conn.apps()[0]["state"] == "finished")
            lines = [each["line"] for each in conn.call("apps/logs", {"name": done["name"]})["lines"]]
    finally:
        bridge.close()
    sent = next(request for service, request in bridge.calls if service == "apps/deploy")["files"]
    return done, sent, lines


def test_a_lamp_with_an_older_library_gets_this_one_and_the_program_imports_it(tmp_path):
    program = tmp_path / "which.py"
    program.write_text(PROGRAM)
    done, sent, lines = run_on(OLD, program)
    assert {"which.py", "lamp/__init__.py", "lamp/client.py", "lamp/_version.py", "websockets/__init__.py",
            "websockets/sync/client.py"} <= set(sent)
    assert not [path for path in sent if not path.endswith((".py", "py.typed")) or "__pycache__" in path]
    assert base64.b64decode(sent["lamp/client.py"]) == (Path(lamp.__file__).parent / "client.py").read_bytes()
    assert (done["library"]["lamp"], done["library"]["shipped"], done["files"]) == ("0.1.23", lamp.__version__, 1)
    assert done["library"]["shipped_files"] == len(sent) - 1
    assert f"{lamp.__version__} True" in lines, lines  # this library, from the program's own folder


def test_a_lamp_with_this_library_or_none_said_gets_the_program_alone(tmp_path):
    program = tmp_path / "which.py"
    program.write_text(PROGRAM)
    for metadata in ({"library": "lampos-kit", "library_version": lamp.__version__}, {}):
        done, sent, lines = run_on(metadata, program)
        assert set(sent) == {"which.py"} and done["library"]["shipped"] is None
        assert f"{lamp.__version__} False" in lines, lines  # the library lm sim runs programs with


def test_lm_deploy_says_in_a_line_what_it_took_along_or_why_not(tmp_path, capsys):
    program = tmp_path / "which.py"
    program.write_text(PROGRAM)
    own = tmp_path / "own"
    (own / "lamp").mkdir(parents=True)
    (own / "main.py").write_text("print('mine')\n")
    (own / "lamp" / "__init__.py").write_text("__version__ = 'mine'\n")
    bridge = lamp_bridge(fast=True, metadata=OLD)
    SimApps(bridge)
    try:
        at = f"127.0.0.1:{bridge.port}"
        assert cli.main(["deploy", str(program), "--lamp", at]) == 0
        out = capsys.readouterr().out.splitlines()
        assert out[0].startswith("deployed which: 1 file, ")
        assert out[1] == f"shipped lampos-kit {lamp.__version__} with the program; the lamp has 0.1.23"
        assert cli.main(["deploy", str(own), "--lamp", at]) == 0
        assert (f"runs with the lamp's lampos-kit 0.1.23, older than this {lamp.__version__}: the program has its own "
                "lamp or websockets folder") in capsys.readouterr().out.splitlines()
    finally:
        bridge.close()
