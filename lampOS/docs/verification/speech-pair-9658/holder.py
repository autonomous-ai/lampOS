"""Silent speech-pair holder runner and offline reducer for #9658."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import resource
import signal
import socket
from statistics import median
import subprocess
import sys

HERE = Path(__file__).resolve().parent
CONFIG = "/etc/lampOS/voice/second.json"
ENV = {
    "LAMP_VOICE_ROUTE", "LAMP_VOICE_SECOND_CONFIG", "LAMP_SECOND_SPEECH",
    "LAMP_SECOND_SPEECH_MODEL", "LAMP_SECOND_SPEECH_BASE_URL",
    "LAMP_SECOND_SPEECH_SOCKET", "LAMP_SECOND_SPEECH_SOCKET_MODEL",
    "LAMP_SECOND_SPEECH_WARM", "LAMP_LANGUAGE_FILE", "LAMP_CHOSEN_VOICE",
    "LAMP_OWN_KEYS", "LAMP_RELAY_ROUTES", "CREDENTIALS_DIRECTORY",
}


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def snapshot():
    raw = subprocess.check_output(["systemctl", "show", "lamp-voice.service",
                                  "-p", "MainPID", "-p", "ActiveState",
                                  "-p", "InvocationID", "-p", "NRestarts"], text=True)
    values = dict(line.split("=", 1) for line in raw.splitlines())
    if (values["ActiveState"] != "active" or int(values["MainPID"]) <= 1
            or len(values["InvocationID"]) != 32):
        raise ValueError("voice service is inactive")
    return values


def unit_environment(pid):
    # systemd can mount its credential directory only in the service namespace.
    proc = Path("/proc") / str(pid)
    env = {}
    for raw in (proc / "environ").read_bytes().split(b"\0"):
        key, sep, value = raw.partition(b"=")
        name = os.fsdecode(key)
        if sep and name in ENV:
            env[name] = os.fsdecode(value)
    if (env.get("LAMP_VOICE_SECOND_CONFIG") != CONFIG or env.get("LAMP_VOICE_ROUTE") != "second"
            or env.get("LAMP_SECOND_SPEECH_MODEL") != "eleven_v4_turbo"
            or env.get("LAMP_SECOND_SPEECH_WARM") != "on"
            or env.get("LAMP_SECOND_SPEECH_SOCKET") == "on"
            or env.get("LAMP_SECOND_SPEECH_SOCKET_MODEL", "eleven_v4_turbo") != "eleven_v4_turbo"):
        raise ValueError("wrong service configuration")
    if "CREDENTIALS_DIRECTORY" in env:
        folder = Path(env["CREDENTIALS_DIRECTORY"])
        if not folder.is_absolute() or ".." in folder.parts:
            raise ValueError("unexpected credential location")
        env["CREDENTIALS_DIRECTORY"] = str(proc / "root" / folder.relative_to("/"))
    return env


def stats(values):
    return {"median_us": median(values), "p90_us": sorted(values)[math.ceil(.90 * len(values)) - 1]}


def report(raw):
    """Only a complete, correctly ordered pair ledger can yield an estimate."""
    lines = raw.splitlines()
    if len(lines) != 42:
        raise ValueError("incomplete run")
    arms = [[], []]
    sizes = [[], []]
    leads = [[], []]
    totals = [[], []]
    stages = {name: [] for name in ('transport', 'upgrade', 'after_ready')}
    for i, line in enumerate(lines):
        fields = line.split()
        if len(fields) != 11 or any(not f.isascii() or not f.isdigit() or len(f) > 12 for f in fields):
            raise ValueError("invalid numeric row")
        pair, pos, arm, status, first, done, count, lead, transport, upgrade, after_ready = map(int, fields)
        if ((pair, pos) != divmod(i, 2) or arm != (pair + pos) % 2 or status != 0
                or not 0 < first <= done <= 12_000_000 or not 0 < count <= 1048576 or count % 2):
            raise ValueError("unqualified row")
        if not 400_000 <= lead <= 500_000:
            raise ValueError("preparation interval outside the declared window")
        if arm:
            if not (0 < upgrade <= after_ready <= first and 0 < transport <= lead + after_ready):
                raise ValueError("inconsistent dialogue opening clocks")
            # The producer records each interval in whole microseconds.
            # Subtracting two floored dial-relative timestamps can add 1 us.
            residual = max(0, transport - lead)
            if residual + upgrade > after_ready + 1:
                raise ValueError("transport and upgrade exceed the observed opening")
            if after_ready > 400_000:
                raise ValueError("dialogue exceeded its post-ready opening budget")
        elif (transport, upgrade, after_ready) != (0, 0, 0):
            raise ValueError("unexpected HTTP preparation clocks")
        if pair:
            leads[arm].append(lead)
            totals[arm].append(lead + first)
            if arm:
                for name, value in zip(stages, (transport, upgrade, after_ready)):
                    stages[name].append(value)
            arms[arm].append(first)
            sizes[arm].append(count)
    saving = [h - w for h, w in zip(*arms)]
    return {"pairs": len(saving), "excluded_warmup_pairs": 1, "http": stats(arms[0]),
            "dialogue": stats(arms[1]), "http_lead": stats(leads[0]),
            "dialogue_lead": stats(leads[1]), "http_start_to_pcm": stats(totals[0]),
            "dialogue_start_to_pcm": stats(totals[1]),
            "dialogue_opening": {k: stats(v) for k, v in stages.items()}, "paired_saving": stats(saving),
            "http_first_saving": stats(saving[1::2]), "dialogue_first_saving": stats(saving[::2]),
            "http_pcm_bytes": [min(sizes[0]), max(sizes[0])],
            "dialogue_pcm_bytes": [min(sizes[1]), max(sizes[1])]}


def run(out):
    if socket.gethostname().split(".")[0] != "lamp-dbda":
        raise ValueError("unexpected lamp")
    pins = json.loads((HERE / "pins.json").read_bytes())
    if set(pins) != {"lamp-voice", "holder.py"} or any(sha(HERE / name) != h for name, h in pins.items()):
        raise ValueError("kit hash mismatch")
    before = snapshot()
    env = unit_environment(int(before["MainPID"]))
    installed = sha(Path("/proc") / before["MainPID"] / "exe")
    out.mkdir(mode=0o700)
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    (out / "before.json").write_text(json.dumps(dict(before, binary_sha256=installed)))
    try:
        with (out / "rows.txt").open("xb") as f:
            result = subprocess.run([str(HERE / "lamp-voice"), "probe-speech-pair", CONFIG],
                                    stdout=f, stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL,
                                    env=env, timeout=600)
    finally:
        after = snapshot()
        (out / "after.json").write_text(json.dumps(after))
        if before != after:
            raise ValueError("voice service changed during probe")
    if result.returncode:
        raise ValueError("probe stopped; partial rows retained")
    summary = report((out / "rows.txt").read_bytes())
    (out / "report.json").write_text(json.dumps(summary) + "\n")
    return summary


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    actions = p.add_mutually_exclusive_group(required=True)
    actions.add_argument("--run", type=Path, metavar="NEW_RESULT_DIR")
    actions.add_argument("--report", type=Path, metavar="ROWS")
    args = p.parse_args()
    os.umask(0o077)
    def interrupted(signum, frame):
        raise InterruptedError("probe interrupted")

    for sig in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, interrupted)
    try:
        summary = run(args.run) if args.run else report(args.report.read_bytes())
    except (OSError, ValueError, subprocess.SubprocessError, KeyError):
        sys.exit("speech pair incomplete")
    print(json.dumps(summary, separators=(",", ":")))
