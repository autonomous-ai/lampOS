#!/usr/bin/python3
import os
import socket
import sys
from pathlib import Path

engine = os.environ["TEST_ENGINE"]
expected = "/var/lib/pai-" + engine + ("/home" if engine in ("claude", "codex") else "")
assert os.environ["HOME"] == expected, os.environ.get("HOME")
h = Path(expected)
if engine in ("codex", "claude"):
    assert not (h / "owner-marker").exists()
    assert (h / ("config.toml" if engine == "codex" else ".claude.json")).stat().st_size
else:
    assert (h / "owner-marker").read_text() == engine
(h / "write-check").write_text(engine)
assert Path("/var/lib/pai/skills/installed").read_text() == "original-skill"
assert not Path("/run/pai-control/admin.sock").exists()
if engine == "codex":
    assert Path(sys.argv[1]).is_file()
for name in ["/run/pai-control/control.sock", "/run/pai-skills/call.sock"]:
    with socket.socket(socket.AF_UNIX) as c:
        c.connect(name)
        c.sendall(engine.encode())
print(engine, "uid", os.getuid(), "home", expected, "control + skills OK")
