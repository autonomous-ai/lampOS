"""Run the generated fixture exclusively inside a private guest mount namespace."""

import os
import platform
import pwd
import socket
import stat
import subprocess
import sys
from pathlib import Path

ENGINES = ["codex", "claude", "hermes", "openclaw"]


def roots(prefix):
    return [Path(f"/var/lib/{prefix}-{name}") for name in ENGINES]


def guest_user(mode):
    marker = Path("/run/pai-guest-rollback")
    if (
        platform.node() != "m3-trusted-test"
        or marker.read_text().strip() != "synthetic stores only"
        or subprocess.run(["systemd-detect-virt", "--quiet"], check=False).returncode
    ):
        raise SystemExit("Requires the isolated synthetic guest")
    user = pwd.getpwnam("lampos" if mode == "seed" else "pai")
    assert user.pw_uid != 0
    return user.pw_uid, user.pw_gid


def seed(entries, uid, gid):
    # A separate 21233 clone only. Never edit an existing engine.
    for root in roots("lampos") + roots("pai"):
        if os.path.lexists(root):
            raise SystemExit(f"Expected absent engine root {root}")
    for path, data in entries.items():
        old = Path(str(path).replace("/pai-", "/lampos-", 1))
        old.parent.mkdir(parents=True, exist_ok=True)
        with old.open("x") as output:
            output.write(data)
        old.chmod(0o755)
    for root in roots("lampos"):
        if root.name in ("lampos-codex", "lampos-claude"):
            (root / "work").mkdir()
        for item in [root, *root.rglob("*")]:
            os.chown(item, uid, gid)
            if item.is_dir():
                item.chmod(0o700)
    print("Seeded four fresh synthetic engine roots")


def check_copies(entries, uid, gid):
    for path, data in entries.items():
        old = Path(str(path).replace("/pai-", "/lampos-", 1))
        assert not old.samefile(path)
        for item in (old, path):
            info = item.lstat()
            assert item.resolve() == item and stat.S_ISREG(info.st_mode)
            assert (info.st_uid, info.st_gid, stat.S_IMODE(info.st_mode)) == (
                uid,
                gid,
                0o755,
            )
            assert item.read_bytes() == data.encode()
    print(len(entries), "engine files match separate backups")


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
    mode = sys.argv[1:] or ["isolated"]
    if mode not in (["seed"], ["kept"], ["isolated"]):
        raise SystemExit("Expected seed, kept or isolated")
    mode = mode[0]
    entries = {
        Path(k): v
        for k, v in files.items()
        if any(r in Path(k).parents for r in roots("pai"))
    }
    uid, gid = (501, 1000) if mode == "isolated" else guest_user(mode)
    if mode == "seed":
        seed(entries, uid, gid)
        return
    if mode == "kept":
        check_copies(entries, uid, gid)
    mounts = ["/tmp", "/var/lib", "/run", "/usr/local", "/var/tmp", "/opt"]
    for root in mounts:
        subprocess.run(["mount", "-n", "-t", "tmpfs", "tmpfs", root], check=True)
        if mode == "kept" and root == "/tmp":
            for source in roots("pai"):
                temp = Path("/tmp") / source.name
                temp.mkdir()
                subprocess.run(["mount", "--bind", source, temp], check=True)
    if mode == "kept":
        for dest in roots("pai"):
            dest.mkdir()
            subprocess.run(
                ["mount", "--move", Path("/tmp") / dest.name, dest], check=True
            )

    def mkdir(path):
        path.mkdir(parents=True, exist_ok=True)
        os.chown(path, uid, gid)

    for name, data in files.items():
        path = Path(name)
        assert ".." not in path.parts and any(
            Path(root) in path.parents for root in mounts
        )
        if mode == "kept" and path in entries:
            continue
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

    for engine in ENGINES * 2:
        home = Path("/var/lib/pai-" + engine)
        if mode == "isolated":
            mkdir(home)
        if engine in ("codex", "claude"):
            home = home / "home"
            if mode == "isolated":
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
