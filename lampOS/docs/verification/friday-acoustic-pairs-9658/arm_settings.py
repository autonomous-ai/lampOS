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
EARLY = "LAMP_SECOND_EARLY_FINALIZE"
FLAGS = (
    MODE,
    "LAMP_SIMPLE_CALL",
    "LAMP_SECOND_PREPARED",
    "LAMP_SECOND_STAGE_CLOCKS",
    EARLY,
    "LAMP_SECOND_FLUX",
    TAIL,
)
# What each Friday arm sets. Any flag an arm leaves out must match the off arm.
ARMS = {
    "off": {MODE: "unset", TAIL: "unset"},
    "end": {MODE: "end", TAIL: "on"},
    "pause": {MODE: "on", TAIL: "on", EARLY: "on"},
}
VARYING = (MODE, TAIL, EARLY)
SESSIONS = re.compile(rb"^(/var/lib/lampOS/voice/sessions/)[0-9a-f]{32}$")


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


def settings(raw, command):
    env = {}
    for item in raw.split(b"\0"):
        if item.startswith(b"LAMP_"):
            key, sep, value = item.partition(b"=")
            if not sep or key in env:
                raise ValueError("ambiguous lamp environment")
            env[key] = value
    flags = {}
    for key in FLAGS:
        value = env.get(key.encode())
        flags[key] = (
            "unset"
            if value is None
            else (
                value.decode("ascii") if value in (b"on", b"off", b"end") else "other"
            )
        )
    # Bind the complete other LAMP settings and argv without exposing their contents.
    varying = {k.encode() for k in VARYING}
    rest = [k + b"=" + v for k, v in sorted(env.items()) if k not in varying]
    # The unit starts the voice with .../voice/sessions/${INVOCATION_ID}, new at
    # every start (11 Dec, #9658): that one argument is hashed as its folder.
    command = b"\0".join(SESSIONS.sub(rb"\1", arg) for arg in command.split(b"\0"))
    digest = hashlib.sha256()
    for field in [*rest, command]:
        digest.update(len(field).to_bytes(8, "big"))
        digest.update(field)
    return flags, digest.hexdigest()


def snapshot(proc_root=Path("/proc")):
    if socket.gethostname().split(".")[0] != "lamp-dbda":
        raise ValueError("expected lamp-dbda")
    start = time.time_ns()
    pid, invocation = service()
    proc = proc_root / str(pid)
    flags, config = settings(
        (proc / "environ").read_bytes(), (proc / "cmdline").read_bytes()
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


def valid(r):
    return (
        r["device"] == "lamp-dbda"
        and set(r["flags"]) == set(FLAGS)
        and set(r["flags"].values()) <= {"on", "off", "unset", "end", "other"}
        and re.fullmatch(
            r"[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}", r["system_boot"]
        )
        and re.fullmatch("[a-f0-9]{32}", r["invocation"])
        and int(r["invocation"], 16)
        and re.fullmatch("[a-f0-9]{64}", r["other_config_sha256"])
        and type(r["pid"]) is int
        and r["pid"] > 1
        and all(type(r[k]) is int for k in ("begin_ns", "end_ns"))
        and 0 < r["begin_ns"] <= r["end_ns"]
    )


def verify_cases(binary, cases):
    """Check every played case: `cases` is a list of (arm, before, after) receipts.

    Each case keeps one unchanged voice invocation between its two reads. Cases
    never overlap and share one system boot, one voice binary and one
    other-settings hash. Cases share an invocation only as one consecutive run
    of one arm (a block: one guarded restart serves it), never across blocks. Each arm's flags are those in
    `ARMS`, and every flag an arm leaves out matches the off arm.
    """
    if not re.fullmatch("[0-9a-f]{64}", binary):
        raise ValueError("invalid expected voice digest")
    labels = {label for label, _, _ in cases}
    if not {"off", "end"} <= labels <= set(ARMS):
        raise ValueError("unsupported arm set")
    samples = [r for _, before, after in cases for r in (before, after)]
    if not all(valid(r) for r in samples):
        raise ValueError("invalid settings receipt")
    keys = ("system_boot", "pid", "invocation", "voice_sha256", "other_config_sha256", "flags")
    for _, before, after in cases:
        if before["end_ns"] >= after["begin_ns"] or any(
            before[k] != after[k] for k in keys
        ):
            raise ValueError("arm observations overlap or the voice changed")
    spans = sorted((b["begin_ns"], a["end_ns"]) for _, b, a in cases)
    if any(prev[1] >= nxt[0] for prev, nxt in zip(spans, spans[1:])):
        raise ValueError("arm brackets overlap")
    if any(r["voice_sha256"] != binary for r in samples):
        raise ValueError("unexpected running voice")
    first = [before for _, before, _ in cases]
    if len({r["system_boot"] for r in first}) != 1:
        raise ValueError("different system boot or reused invocation")
    runs = []  # (invocation, arm) of each consecutive run of one invocation
    for (label, before, _) in sorted(cases, key=lambda c: c[1]["begin_ns"]):
        if not runs or runs[-1][0] != before["invocation"]:
            runs.append((before["invocation"], label))
        elif runs[-1][1] != label:
            raise ValueError("one invocation served two arms")
    if len({inv for inv, _ in runs}) != len(runs):
        raise ValueError("different system boot or reused invocation")
    if len({r["other_config_sha256"] for r in first}) != 1:
        raise ValueError("other settings differ between arms")
    offs = [before["flags"] for label, before, _ in cases if label == "off"]
    if any(f != offs[0] for f in offs):
        raise ValueError("the off arm's settings changed")
    off = offs[0]
    for label, before, _ in cases:
        wanted = ARMS[label]
        for k in FLAGS:
            if before["flags"][k] != wanted.get(k, off[k]):
                raise ValueError(f"the requested {label} arm was not observed")
    if off["LAMP_SECOND_PREPARED"] != "on":
        raise ValueError("the requested prepared-chat arms were not observed")
    return {
        "voice_sha256": binary,
        "other_config_sha256": first[0]["other_config_sha256"],
        "simple_call": off["LAMP_SIMPLE_CALL"],
        "provider_clocks": off["LAMP_SECOND_STAGE_CLOCKS"],
        "early_finalize": off[EARLY],
        "flux_setting": off["LAMP_SECOND_FLUX"],
        "cases": {label: sum(1 for x, _, _ in cases if x == label) for label in sorted(labels)},
    }


def compare_arms(binary, arms):
    """`arms` maps "off", "end" and optionally "pause" to one (before, after) pair."""
    if set(arms) not in ({"off", "end"}, {"off", "end", "pause"}):
        raise ValueError("unsupported arm set")
    result = verify_cases(binary, [(label, *pair) for label, pair in arms.items()])
    del result["cases"]
    result.update(
        {
            f"{label}_bracket_ns": [before["end_ns"], after["begin_ns"]]
            for label, (before, after) in arms.items()
        }
    )
    return result


def compare(binary, off_before, off_after, on_before, on_after):
    """The two-arm form: ordinary End against End-only with connection reuse."""
    result = compare_arms(
        binary, {"off": (off_before, off_after), "end": (on_before, on_after)}
    )
    result["on_bracket_ns"] = result.pop("end_bracket_ns")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("observe")
    analysis = sub.add_parser("compare")
    analysis.add_argument("voice_sha256")
    for name in ("off_before", "off_after", "on_before", "on_after"):
        analysis.add_argument(name, type=Path)
    analysis.add_argument(
        "--pause", nargs=2, type=Path, metavar=("BEFORE", "AFTER"),
        help="receipts bracketing the pause-gated arm",
    )
    args = parser.parse_args()
    if args.command == "observe":
        result = snapshot()
    else:
        read = lambda path: json.loads(path.read_bytes())
        arms = {
            "off": (read(args.off_before), read(args.off_after)),
            "end": (read(args.on_before), read(args.on_after)),
        }
        if args.pause:
            arms["pause"] = tuple(map(read, args.pause))
        result = compare_arms(args.voice_sha256, arms)
    print(json.dumps(result))
