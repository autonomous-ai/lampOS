#!/usr/bin/env python3
"""Operator's lamp-dbda service override for the 9 December paired ROW."""

import fcntl
import hashlib
import json
import os
import re
import signal
import socket
import subprocess as sp
import sys
import time
from pathlib import Path

UNIT = "lamp-voice.service"
TIMER = "lamp-row-9216-restore"
STAGE = Path("/var/lib/lamp-row-9216")
WORK = Path("/run/lamp-row-9216")
STATE = WORK / "state.json"
DROP = Path("/run/systemd/system/lamp-voice.service.d/zz-9216-row.conf")
CURRENT = Path("/opt/lampOS/voice/current/lamp-voice")
UPDATE = Path("/var/lib/lampos-update")
FLAG = b"LAMP_ENDPOINT_CALLED_QUESTION"
CANDIDATE = "46bb37d9a4132e74516c29f48eeaa338e8d8b9381341b60003f23f8b7c8e47c3"
STABLE = {
    18572: "8a4503426fe9485f5347939705f0f36860ccbe61942690cf4a740a35c466e70f",
}
START, END = 1796799600, 1796804520  # 14:00 to 15:22 GMT+7; eight minutes for put-back.


def require(ok, why):
    if not ok:
        raise RuntimeError(why)


def sha(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for data in iter(lambda: f.read(1024 * 1024), b""):
            h.update(data)
    return h.hexdigest()


def command(*args):
    return sp.check_output(args, timeout=45, text=True).strip()


def prop(name):
    return command("systemctl", "show", UNIT, "-p", name, "--value")


def installed():
    seq = json.loads((UPDATE / "state.json").read_text())["installed"]["sequence"]
    require(seq in STABLE and sha(CURRENT) == STABLE[seq], "installed voice mismatch")
    require(not (UPDATE / "journal.json").exists(), "update in progress")
    return seq


def process():
    pid = int(prop("MainPID"))
    require(pid > 1 and prop("ActiveState") == "active", "voice is not active")
    proc = Path("/proc") / str(pid)
    env = sorted(
        x
        for x in (proc / "environ").read_bytes().split(b"\0")
        if x.startswith(b"LAMP_")
    )
    flags = [x.partition(b"=")[2].decode() for x in env if x.partition(b"=")[0] == FLAG]
    require(len(flags) <= 1, "ambiguous switch")
    rest = [x for x in env if x.partition(b"=")[0] != FLAG]
    invocation = prop("InvocationID")
    require(
        re.fullmatch(r"[0-9a-f]{32}", invocation) and int(invocation, 16),
        "invalid invocation",
    )
    return {
        "voice": sha(proc / "exe"),
        "flag": flags[0] if flags else None,
        "config": hashlib.sha256(
            b"\0".join(rest) + b"\0" + (proc / "cmdline").read_bytes()
        ).hexdigest(),
        "invocation": invocation,
        "pid": pid,
    }


def latest(topic, fresh=None):
    path = Path("/run/lampos-bus") / topic / "latest"
    header, body = path.read_bytes().split(b"\n", 1)
    meta = json.loads(header)
    require(
        meta["topic"] == topic and meta["kind"] == "latest" and meta["enc"] == "json",
        "invalid " + topic,
    )
    if meta.get("clock") is not None:
        require(
            meta["clock"]
            == Path("/proc/sys/kernel/random/boot_id").read_text().strip(),
            "different boot",
        )
    if fresh is not None:
        ttl = meta.get("expires_ms")
        if ttl is not None:
            fresh = min(fresh, ttl / 1000)
        require(
            abs(time.time() - meta["at_unix_ms"] / 1000) <= fresh + 0.5,
            "stale wall stamp " + topic,
        )
        age = time.monotonic() - meta["at_us"] / 1e6
        require(0 <= age <= fresh, "stale " + topic)
    return json.loads(body)


def empty_room():
    require(
        latest("humans/faces/tracked", 3).get("faces") == [], "face present or unknown"
    )
    require(
        latest("voice/mute", 3).get("muted") is False, "voice mute is on or unknown"
    )


def save(data, path=None):
    path = STATE if path is None else path
    tmp = path.with_suffix(".new")
    tmp.write_text(json.dumps(data))
    tmp.replace(path)


def timer_active():
    return (
        sp.run(
            ["systemctl", "is-active", "--quiet", TIMER + ".timer"], check=False
        ).returncode
        == 0
    )


def guarded(state):
    require(
        START <= time.time() < END - 25 and timer_active(),
        "outside slot or rollback not armed",
    )
    require(
        installed() == state["seq"] and CURRENT.resolve() == Path(state["path"]),
        "baseline changed",
    )
    empty_room()


def install():
    require(
        not STATE.exists() and not os.path.lexists(DROP) and not timer_active(),
        "trial already exists",
    )
    require(START <= time.time() < END - 120, "outside trial slot")
    seq, p = installed(), process()
    require(
        p["voice"] == STABLE[seq] and p["flag"] in (None, "off"),
        "baseline process mismatch",
    )
    require(
        not any(x.startswith("/run/") for x in prop("DropInPaths").split()),
        "runtime override present",
    )
    path = CURRENT.resolve(strict=True)
    require(
        path.parent.parent == CURRENT.parent.parent and path.name == "lamp-voice",
        "unexpected voice path",
    )
    require(sha(STAGE / "lamp-voice") == CANDIDATE, "candidate digest mismatch")
    empty_room()
    STATE.with_name("restored.json").unlink(missing_ok=True)
    save({"seq": seq, "path": str(path), "baseline": p, "arm": None})
    try:
        command(
            "systemd-run",
            "--quiet",
            "--collect",
            "--unit=" + TIMER,
            "--property=Restart=on-failure",
            "--property=RestartSec=5s",
            "--on-calendar=2026-12-09 08:22:00 UTC",
            "--timer-property=AccuracySec=1s",
            "/usr/bin/python3",
            "-Es",
            str(STAGE / "board.py"),
            "restore",
        )
        require(timer_active(), "rollback timer failed")
        # The service namespace uses the staged executable on /var/lib.
        output = command(
            "systemd-run",
            "--quiet",
            "--wait",
            "--pipe",
            "--collect",
            "--property=BindReadOnlyPaths="
            + str(STAGE / "lamp-voice")
            + ":"
            + str(path),
            str(path),
            "turn-times",
            str(WORK / "empty"),
        )
        require(
            json.loads(output).get("source_timed_turns") == 0,
            "candidate preflight failed",
        )
    except BaseException:
        restore()
        raise


def check(state):
    guarded(state)
    p = process()
    require(
        state["arm"] in ("on", "off")
        and (p["voice"], p["flag"], p["config"], p["invocation"])
        == (CANDIDATE, state["arm"], state["baseline"]["config"], state["invocation"]),
        "arm identity or environment changed",
    )
    return p


def override(path, arm):
    return (
        "[Service]\nBindReadOnlyPaths="
        + str(STAGE / "lamp-voice")
        + ":"
        + path
        + "\nEnvironment="
        + FLAG.decode()
        + "="
        + arm
        + "\n"
    )


def switch(arm):
    state = json.loads(STATE.read_text())
    guarded(state)
    if state["arm"] is not None:
        check(state)
    else:
        require(process() == state["baseline"], "baseline changed before arm")
    DROP.parent.mkdir(parents=True, exist_ok=True)
    content = override(state["path"], arm)
    tmp = WORK / "arm.conf"
    tmp.write_text(content)
    tmp.chmod(0o644)
    tmp.replace(DROP)
    command("systemctl", "daemon-reload")
    command("systemctl", "restart", UNIT)
    state.update(arm=arm, invocation=prop("InvocationID"))
    save(state)
    time.sleep(2)
    return check(state)


def restore():
    receipt_path = STATE.with_name("restored.json")
    if not STATE.exists():
        require(not os.path.lexists(DROP), "orphaned override")
        if receipt_path.exists():
            last = json.loads(receipt_path.read_text())
            require(
                not timer_active()
                and installed() == last["sequence"]
                and process() == last["process"],
                "restored service changed",
            )
            require(
                latest("voice/mute", 3).get("muted") is False, "restored voice is muted"
            )
            print(json.dumps(last["receipt"]))
        return
    state = json.loads(STATE.read_text())
    if os.path.lexists(DROP):
        require(
            not DROP.is_symlink()
            and DROP.read_text() in [override(state["path"], a) for a in ("on", "off")],
            "trial override was replaced externally",
        )
        DROP.unlink()
    # Always reload and check the running image, including a retry after loss of SSH.
    command("systemctl", "daemon-reload")
    base = state["baseline"]
    try:
        already = process()
    except (OSError, RuntimeError, ValueError, sp.SubprocessError):
        already = {}
    keys = ("voice", "flag", "config")
    if any(already.get(k) != base[k] for k in keys):
        command("systemctl", "restart", UNIT)
    p = process()
    require(
        installed() == state["seq"] and all(p[k] == base[k] for k in keys),
        "restore unverified",
    )
    # Allow the restored voice its first mute heartbeat.
    until = time.monotonic() + 8
    while True:
        try:
            require(
                latest("voice/mute", 3).get("muted") is False, "restored voice is muted"
            )
            break
        except (KeyError, ValueError, OSError, RuntimeError):
            if time.monotonic() >= until:
                raise
            time.sleep(0.25)
    if timer_active():
        command("systemctl", "stop", TIMER + ".timer")
    require(not timer_active(), "rollback timer remains armed")
    receipt = {
        "restored": True,
        "sequence": state["seq"],
        "sha256": p["voice"],
        "pid": p["pid"],
    }
    save({"process": p, "sequence": state["seq"], "receipt": receipt}, receipt_path)
    STATE.unlink()
    print(json.dumps(receipt))


def main():
    require(
        os.geteuid() == 0 and socket.gethostname().split(".")[0] == "lamp-dbda",
        "wrong host or uid",
    )
    os.umask(0o077)
    (action,) = sys.argv[1:]
    paths = [STAGE, Path(__file__)]
    if action != "restore":
        paths.append(STAGE / "lamp-voice")
    for p in paths:
        require(
            not p.is_symlink()
            and p.stat().st_uid == 0
            and not p.stat().st_mode & 0o022,
            "kit must be root-owned and non-writable by others",
        )
    WORK.mkdir(mode=0o700, exist_ok=True)
    require(
        not WORK.is_symlink()
        and WORK.stat().st_uid == 0
        and WORK.stat().st_mode & 0o077 == 0,
        "unsafe state directory",
    )
    (WORK / "empty").mkdir(exist_ok=True)
    with (WORK / "lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if action == "install":
            install()
        elif action == "restore":
            restore()
        elif action in ("off", "on"):
            try:
                print(json.dumps(switch(action)))
            except BaseException:
                restore()
                raise
        elif action == "settle":
            state = json.loads(STATE.read_text())
            check(state)
            # Do not hold the restore lock while waiting for the room.
            fcntl.flock(lock, fcntl.LOCK_UN)
            start = time.monotonic()
            resting = start
            while time.monotonic() - resting < 22:
                require(
                    time.time() < END - 25 and time.monotonic() - start < 55,
                    "room did not settle",
                )
                empty_room()
                if latest("voice/state", 3).get("state") != "resting":
                    resting = time.monotonic()
                time.sleep(0.25)
            check(state)
        elif action == "guard":
            state = json.loads(STATE.read_text())
            print(json.dumps(check(state)))
        else:
            raise ValueError("unknown action")


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    main()
