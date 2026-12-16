"""Run the generated fixture exclusively inside a private guest mount namespace."""

import os
import platform
import socket
import subprocess
import sys
from pathlib import Path


def run(files):
    if (
        not __debug__
        or platform.machine() != "aarch64"
        or os.geteuid() != 0
        or sys.version_info < (3, 9)
        or os.path.samefile("/proc/1/ns/mnt", "/proc/self/ns/mnt")
    ):
        raise SystemExit("Use unshare in a disposable ARM64 guest with Python 3.9+")
    subprocess.run(["mount", "--make-rprivate", "/"], check=True)
    roots = ["/var/lib", "/run", "/usr/local", "/tmp", "/var/tmp", "/opt"]
    for root in roots:
        subprocess.run(["mount", "-n", "-t", "tmpfs", "tmpfs", root], check=True)

    uid, gid = 501, 1000

    def mkdir(path):
        path.mkdir(parents=True, exist_ok=True)
        os.chown(path, uid, gid)

    for name, data in files.items():
        path = Path(name)
        assert ".." not in path.parts and any(
            Path(root) in path.parents for root in roots
        )
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(data)
        path.chmod(0o755)

    def fingerprint():
        return [
            (s.st_ino, s.st_mtime_ns, p.read_bytes())
            for p in map(Path, files)
            for s in [p.stat()]
        ]

    before = fingerprint()
    engines = ["codex", "claude", "hermes", "openclaw"]
    work = Path("/var/lib/pai-tasks/harnesses/pai-tasks")
    mkdir(work)
    listeners = []
    for name in ["/run/pai-control/control.sock", "/run/pai-skills/call.sock"]:
        mkdir(Path(name).parent)
        sock = socket.socket(socket.AF_UNIX)
        sock.bind(name)
        os.chown(name, uid, gid)
        sock.listen()
        sock.settimeout(2)
        listeners.append(sock)
    Path("/run/pai-control/admin.sock").touch()

    for engine in engines * 2:
        home = Path("/var/lib/pai-" + engine)
        mkdir(home)
        if engine in ("codex", "claude"):
            home = home / "home"
            mkdir(home)
        env = {
            "PATH": "/usr/local/bin:/usr/bin:/bin",
            "HOME": "/var/lib/pai-tasks",
            "TEST_ENGINE": engine,
            "LAMP_OPENCLAW_GATEWAY": "on",
        }
        subprocess.run(
            ["/usr/local/bin/" + engine, "--probe"],
            cwd=work,
            env=env,
            user=uid,
            group=gid,
            extra_groups=[],
            timeout=20,
            check=True,
        )
        assert (home / "owner-marker").read_text() == engine
        assert (home / "write-check").exists() == (engine in ("hermes", "openclaw"))
        for sock in listeners:
            with sock.accept()[0] as conn:
                conn.settimeout(2)
                assert conn.recv(16) == engine.encode()
    assert before == fingerprint()
    print("8/8 synthetic launches, all fixture files unchanged")
