"""Read-only before/after voice identity receipt for the 18263 desk run.

Run in the operator's existing read-authorized Linux session. JSON goes to
stdout only after both the install record and the running binaries agree.
"""

import hashlib
import json
import re
import socket
import subprocess
import sys
from pathlib import Path

SEQUENCE = 18263
COMMIT = "e448501aa1f4f426e023c7977011ab317f361da9"
VOICE = "475ebf8eba60784f3ca07eb63195f697192e87d50bc954a2644adaf1dcc84a5b"
STATE = Path("/var/lib/lampos-update/state.json")
EXE = Path("/opt/lampOS/voice/current/lamp-voice")
PROC = Path("/proc")
PROPERTIES = "ActiveState,SubState,MainPID,InvocationID,NeedDaemonReload,FragmentPath,DropInPaths"


def sha(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def unit():
    out = subprocess.check_output(
        ["systemctl", "show", "--property=" + PROPERTIES, "lamp-voice.service"],
        text=True,
    )
    fields = dict(line.split("=", 1) for line in out.splitlines())
    if (
        (fields["ActiveState"], fields["SubState"], fields["NeedDaemonReload"])
        != ("active", "running", "no")
        or not re.fullmatch("[0-9a-f]{32}", fields["InvocationID"])
        or fields["InvocationID"] == "0" * 32
        or int(fields["MainPID"]) <= 1
    ):
        raise ValueError(
            "voice unit is not running with a current loaded configuration"
        )
    return fields


def live_roles(proc, pid):
    main = proc / str(pid)
    # Linux records children per thread. The voice coordinator spawns the
    # second-route worker with argv[1:3] == ["worker", "second"].
    children = set()
    for path in (main / "task").glob("*/children"):
        try:
            children.update(int(s) for s in path.read_text().split())
        except FileNotFoundError:
            continue
    matches = []
    for child in sorted(children):
        cmd = proc / str(child) / "cmdline"
        try:
            if cmd.read_bytes().split(b"\0")[1:3] == [b"worker", b"second"]:
                matches.append(child)
        except FileNotFoundError:
            continue
    if len(matches) != 1 or (main / "cmdline").read_bytes().split(b"\0")[1:2] != [
        b"serve"
    ]:
        raise ValueError("expected the serving coordinator and one second-route child")
    return {"coordinator": pid, "second": matches[0]}


def starts(proc, roles):
    # comm in /proc/PID/stat is parenthesized and can contain spaces or ')'.
    return {
        role: int((proc / str(pid) / "stat").read_text().rsplit(")", 1)[1].split()[19])
        for role, pid in roles.items()
    }


def installed():
    record = json.loads(STATE.read_text())["installed"]
    if (record["sequence"], record["commit"]) != (SEQUENCE, COMMIT):
        raise ValueError("installed release differs from the 18263 receipt")
    return record


def snapshot(expected_host):
    host = socket.gethostname().split(".")[0]
    if host != expected_host:
        raise ValueError("unexpected lamp hostname")
    release = installed()
    boot = (PROC / "sys/kernel/random/boot_id").read_text().strip()
    props = unit()
    roles = live_roles(PROC, int(props["MainPID"]))
    ticks = starts(PROC, roles)
    for role, pid in roles.items():
        running = PROC / str(pid) / "exe"
        if not running.samefile(EXE) or sha(running) != VOICE:
            raise ValueError(
                f"running {role} does not match the installed release executable"
            )
    # Capture file fingerprints to compare each end, including pre-existing drop-ins.
    paths = [props["FragmentPath"], *props["DropInPaths"].split()]
    config = {p: sha(Path(p)) for p in paths}
    if (
        unit() != props
        or installed() != release
        or live_roles(PROC, roles["coordinator"]) != roles
        or starts(PROC, roles) != ticks
    ):
        raise ValueError("voice identity changed during the snapshot")
    return {
        "lamp": host,
        "boot": boot,
        "installed": release,
        "invocation": props["InvocationID"],
        "pids": roles,
        "start_ticks": ticks,
        "voice_sha256": VOICE,
        "unit_files": config,
    }


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: kr3_voice_identity.py EXPECTED_LAMP_HOSTNAME")
    try:
        print(json.dumps(snapshot(sys.argv[1]), sort_keys=True))
    except (OSError, KeyError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(f"voice identity unavailable: {error}")
