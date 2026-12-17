"""pai deploy and pai.deploy take this library along when the robot's is older. Build 17853's bridge
carries 0.1.23, and a program using pai.run, pai.light or gesture failed when deployed there (3 Dec).
The bridge's bootstrap puts the program's folder on sys.path before the library it carries (apps.rs,
BOOT: sys.path[:0] = [app, lib]), so the program imports the library that came with it. Here on pai
sim's own apps (SimApps, the same bootstrap), behind a bridge that says which library it carries."""

from __future__ import annotations

import base64
import time
from pathlib import Path

import pai
from pai import cli
from pai.testing import SimApps, lamp_bridge

# The library it runs with, and whether it came from the program's own folder.
PROGRAM = "import pai, os\nprint(pai.__version__, os.path.realpath(pai.__file__).startswith(os.path.realpath('.')), flush=True)\n"
OLD = {"library": "physical-ai-sdk", "library_version": "0.1.23"}


def until(ready, timeout: float = 10.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.05)


def run_on(metadata: dict, path: Path, library: Path | None = None) -> tuple[dict, dict, list[str]]:
    """Deploy ``path`` to pai sim's apps behind a bridge saying ``metadata`` (and running programs
    with ``library``, when given): what came back, the files sent, and what the program said."""
    bridge = lamp_bridge(fast=True, metadata=metadata)
    SimApps(bridge, library)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as conn:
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
    assert {"which.py", "pai/__init__.py", "pai/client.py", "pai/_version.py", "websockets/__init__.py",
            "websockets/sync/client.py"} <= set(sent)
    assert not [path for path in sent if not path.endswith((".py", "py.typed")) or "__pycache__" in path]
    assert base64.b64decode(sent["pai/client.py"]) == (Path(pai.__file__).parent / "client.py").read_bytes()
    assert (done["library"]["robot"], done["library"]["shipped"], done["files"]) == ("0.1.23", pai.__version__, 1)
    assert done["library"]["shipped_files"] == len(sent) - 1
    assert f"{pai.__version__} True" in lines, lines  # this library, from the program's own folder


def stable_library(tmp_path: Path) -> Path:
    """A stable lamp's library before the rename (build 21233): lamp, and no pai."""
    folder = tmp_path / "stable-library"
    (folder / "lamp").mkdir(parents=True, exist_ok=True)
    (folder / "lamp" / "__init__.py").write_text("__version__ = '0.1.110'\n")
    return folder


def test_a_stable_lamp_of_the_former_name_gets_this_library_and_the_program_imports_pai(tmp_path):
    # Build 21233's bridge says lampos-kit 0.1.110 and gives programs lamp, not pai (17 Dec, on a lamp).
    program = tmp_path / "which.py"
    program.write_text(PROGRAM)
    for name, version in (("lampos-kit", "0.1.110"), ("lampos", "0.2.0"), ("physical-ai", "0.1.113rc1")):
        done, sent, lines = run_on({"library": name, "library_version": version}, program, stable_library(tmp_path))
        assert {"which.py", "pai/__init__.py", "websockets/__init__.py"} <= set(sent)
        assert (done["library"]["robot"], done["library"]["shipped"]) == (f"{name} {version}", pai.__version__)
        assert f"{pai.__version__} True" in lines, lines


def test_a_lamp_with_this_library_or_none_said_gets_the_program_alone(tmp_path):
    program = tmp_path / "which.py"
    program.write_text(PROGRAM)
    for metadata in ({"library": "physical-ai-sdk", "library_version": pai.__version__}, {}):
        done, sent, lines = run_on(metadata, program)
        assert set(sent) == {"which.py"} and done["library"]["shipped"] is None
        assert f"{pai.__version__} False" in lines, lines  # the library pai sim runs programs with


def test_lm_deploy_says_in_a_line_what_it_took_along_or_why_not(tmp_path, capsys):
    program = tmp_path / "which.py"
    program.write_text(PROGRAM)
    own = tmp_path / "own"
    (own / "pai").mkdir(parents=True)
    (own / "main.py").write_text("print('mine')\n")
    (own / "pai" / "__init__.py").write_text("__version__ = 'mine'\n")
    bridge = lamp_bridge(fast=True, metadata=OLD)
    SimApps(bridge)
    try:
        at = f"127.0.0.1:{bridge.port}"
        assert cli.main(["deploy", str(program), "--robot", at]) == 0
        out = capsys.readouterr().out.splitlines()
        assert out[0].startswith("deployed which: 1 file, ")
        assert out[1] == f"shipped physical-ai-sdk {pai.__version__} with the program; the robot has 0.1.23"
        assert cli.main(["deploy", str(own), "--robot", at]) == 0
        assert (f"runs with the robot's physical-ai-sdk 0.1.23, older than this {pai.__version__}: the program has its own "
                "lamp or websockets folder") in capsys.readouterr().out.splitlines()
    finally:
        bridge.close()
