"""Observe the running Friday voice, or compare two pairs of offline settings receipts."""

import argparse
import hashlib
import json
import re
import socket
import subprocess
import time
from pathlib import Path

UNIT = "lamp-voice.service"
MODE = "LAMP_SECOND_PAUSE_CHAT"
TAIL = "LAMP_SECOND_CHAT_HTTP_TAIL"
ONE_HOP = "LAMP_VOICE_ONE_HOP"
FLAGS = (
    MODE,
    "LAMP_SIMPLE_CALL",
    "LAMP_SECOND_PREPARED",
    "LAMP_SECOND_STAGE_CLOCKS",
    "LAMP_SECOND_EARLY_FINALIZE",
    "LAMP_SECOND_FLUX",
)


def observed_flags(mode):
    if mode == MODE:
        return FLAGS
    if mode in (TAIL, ONE_HOP):
        return (*FLAGS, mode)
    raise ValueError("unknown comparison")


def service():
    raw = subprocess.check_output(
        [
            "systemctl",
            "show",
            UNIT,
            "-p",
            "MainPID",
            "-p",
            "ActiveState",
            "-p",
            "InvocationID",
        ],
        text=True,
        timeout=10,
    )
    props = dict(line.split("=", 1) for line in raw.splitlines())
    pid, invocation = int(props["MainPID"]), props["InvocationID"]
    if (
        props["ActiveState"] != "active"
        or pid <= 1
        or not re.fullmatch("[a-f0-9]{32}", invocation)
        or not int(invocation, 16)
    ):
        raise ValueError("no active voice invocation")
    return pid, invocation


SESSIONS = re.compile(rb"^(/var/lib/lampOS/voice/sessions/)[0-9a-f]{32}$")


def settings(raw, command, mode=MODE):
    env = {}
    for item in raw.split(b"\0"):
        if item.startswith(b"LAMP_"):
            key, sep, value = item.partition(b"=")
            if not sep or key in env:
                raise ValueError("ambiguous lamp environment")
            env[key] = value
    flags = {}
    for key in observed_flags(mode):
        value = env.get(key.encode())
        flags[key] = (
            "unset"
            if value is None
            else (
                value.decode("ascii") if value in (b"on", b"off", b"end") else "other"
            )
        )
    # Bind the complete other LAMP settings and argv without exposing their contents.
    rest = [k + b"=" + v for k, v in sorted(env.items()) if k != mode.encode()]
    # The unit starts the voice with .../voice/sessions/${INVOCATION_ID}, new at
    # every start (12 Dec, #9658/#9422): that one argument is hashed as its folder.
    command = b"\0".join(SESSIONS.sub(rb"\1", arg) for arg in command.split(b"\0"))
    digest = hashlib.sha256()
    for field in [*rest, command]:
        digest.update(len(field).to_bytes(8, "big"))
        digest.update(field)
    return flags, digest.hexdigest()


def snapshot(proc_root=Path("/proc"), mode=MODE):
    if socket.gethostname().split(".")[0] != "lamp-dbda":
        raise ValueError("expected lamp-dbda")
    start = time.time_ns()
    pid, invocation = service()
    proc = proc_root / str(pid)
    flags, config = settings(
        (proc / "environ").read_bytes(), (proc / "cmdline").read_bytes(), mode
    )
    with (proc / "exe").open("rb") as stream:
        hasher = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            hasher.update(chunk)
        binary = hasher.hexdigest()
    boot = (proc_root / "sys/kernel/random/boot_id").read_text().strip()
    if service() != (pid, invocation):
        raise ValueError("voice changed during observation")
    finish = time.time_ns()
    if finish < start:
        raise ValueError("wall clock moved backward during observation")
    return {
        "device": "lamp-dbda",
        "system_boot": boot,
        "pid": pid,
        "invocation": invocation,
        "voice_sha256": binary,
        "other_config_sha256": config,
        "flags": flags,
        "begin_ns": start,
        "end_ns": finish,
    }


def compare(binary, off_before, off_after, on_before, on_after, mode=MODE):
    flags = observed_flags(mode)
    if not re.fullmatch("[0-9a-f]{64}", binary):
        raise ValueError("invalid expected voice digest")
    samples = (off_before, off_after, on_before, on_after)
    for r in samples:
        if (
            r["device"] != "lamp-dbda"
            or set(r["flags"]) != set(flags)
            or not set(r["flags"].values()) <= {"on", "off", "unset", "end", "other"}
            or not re.fullmatch(
                r"[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}", r["system_boot"]
            )
            or not re.fullmatch("[a-f0-9]{32}", r["invocation"])
            or not int(r["invocation"], 16)
            or not re.fullmatch("[a-f0-9]{64}", r["other_config_sha256"])
            or type(r["pid"]) is not int
            or r["pid"] <= 1
            or not all(type(r[k]) is int for k in ("begin_ns", "end_ns"))
            or not 0 < r["begin_ns"] <= r["end_ns"]
        ):
            raise ValueError("invalid settings receipt")
    for before, after in ((off_before, off_after), (on_before, on_after)):
        keys = (
            "system_boot",
            "pid",
            "invocation",
            "voice_sha256",
            "other_config_sha256",
            "flags",
        )
        if before["end_ns"] >= after["begin_ns"] or any(
            before[k] != after[k] for k in keys
        ):
            raise ValueError("arm observations overlap or the voice changed")
    if not (
        off_after["end_ns"] < on_before["begin_ns"]
        or on_after["end_ns"] < off_before["begin_ns"]
    ):
        raise ValueError("arm brackets overlap")
    if any(r["voice_sha256"] != binary for r in samples):
        raise ValueError("unexpected running voice")
    if (
        off_before["system_boot"] != on_before["system_boot"]
        or off_before["invocation"] == on_before["invocation"]
    ):
        raise ValueError("different system boot or reused invocation")
    a, b = off_before["flags"], on_before["flags"]
    if off_before["other_config_sha256"] != on_before["other_config_sha256"] or any(
        a[k] != b[k] for k in flags if k != mode
    ):
        raise ValueError("other settings differ between arms")
    if mode in (TAIL, ONE_HOP):
        if (a[mode], b[mode]) != ("unset", "on") or a["LAMP_SIMPLE_CALL"] != "on" or a[MODE] != "unset":
            raise ValueError("wrong transport trial settings")
    elif (a[MODE], b[MODE]) != ("unset", "end") or a["LAMP_SECOND_PREPARED"] != "on":
        raise ValueError("the requested prepared-chat arms were not observed")
    return {
        "voice_sha256": binary,
        "other_config_sha256": off_before["other_config_sha256"],
        "simple_call": a["LAMP_SIMPLE_CALL"],
        "provider_clocks": a["LAMP_SECOND_STAGE_CLOCKS"],
        "early_finalize": a["LAMP_SECOND_EARLY_FINALIZE"],
        "flux_setting": a["LAMP_SECOND_FLUX"],
        "off_bracket_ns": [off_before["end_ns"], off_after["begin_ns"]],
        "on_bracket_ns": [on_before["end_ns"], on_after["begin_ns"]],
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    trial = parser.add_mutually_exclusive_group()
    trial.add_argument("--chat-tail", action="store_const", const=TAIL, dest="mode")
    trial.add_argument("--one-hop", action="store_const", const=ONE_HOP, dest="mode")
    parser.set_defaults(mode=MODE)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("observe")
    analysis = sub.add_parser("compare")
    analysis.add_argument("voice_sha256")
    for name in ("off_before", "off_after", "on_before", "on_after"):
        analysis.add_argument(name, type=Path)
    args = parser.parse_args()
    mode = args.mode
    if args.command == "observe":
        result = snapshot(mode=mode)
    else:
        paths = (args.off_before, args.off_after, args.on_before, args.on_after)
        result = compare(
            args.voice_sha256, *(json.loads(path.read_bytes()) for path in paths), mode=mode
        )
    print(json.dumps(result))
