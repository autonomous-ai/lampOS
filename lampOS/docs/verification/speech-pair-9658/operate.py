"""Run one paired probe, collect its results, then remove its verified staging files."""
import argparse
from dataclasses import dataclass, replace
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

@dataclass(frozen=True)
class Probe:
    digest: str
    stage_prefix: str
    files: tuple
    kit_files: tuple
    invoke: str


SPEECH = Probe(
    "0fc8da078f00205616aa266776420ce5e0efe4bbbbe49d0d10e296c11886943d",
    "/var/lib/9658-speech.",
    ("probe.exit", "results/before.json", "results/after.json", "results/rows.txt", "results/report.json"),
    ("holder.py", "pins.json"),
    'python3 -I holder.py --run results >&2 || rc=$?',
)
PREPARED = replace(
    SPEECH, digest="0041e20c4458c5da7a74787e81b57d2d937c1a1dc45e171167df4c65c4b5185c",
    stage_prefix="/var/lib/9658-speech-prepared.",
)
CHAT = Probe(
    "fe331ee00df36fb53470548df552c98c6617eb168803280c08d5743b0305c3d9",
    "/var/lib/9658-http-tail.",
    ("probe.exit", "results/service.before", "results/service.after", "results/installed-voice.sha256",
     "results/report.txt", *(f"results/{n}.{ext}" for n in range(1, 5) for ext in ("log", "stderr", "rows"))),
    ("http-tail-probe.sh", "http-tail-report.py", "SHA256SUMS"),
    """./http-tail-probe.sh /etc/lampOS/voice/second.json "$PWD/results" >&2 || rc=$?
if test -d results; then
    pid=$(systemctl show lamp-voice.service -p MainPID --value) &&
        sha256sum "/proc/$pid/exe" > results/installed-voice.sha256 || rc=1
fi""",
)
SSH = ("ssh", "lamp-dbda")


def checked_stage(stage, probe):
    if not re.fullmatch(re.escape(probe.stage_prefix) + "[A-Za-z0-9]{6}", stage):
        raise ValueError("unexpected remote staging path")


def remote(stage, command, probe, **kwargs):
    checked_stage(stage, probe)
    return subprocess.run([*SSH, f"cd {stage} && {command}"], check=True, **kwargs)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def run(kit, out, probe):
    if digest(kit.read_bytes()) != probe.digest:
        raise ValueError("wrong input kit")
    out.mkdir(mode=0o700)
    stage = subprocess.check_output([*SSH, f"umask 077; mktemp -d {probe.stage_prefix}XXXXXX"],
                                    text=True).strip()
    checked_stage(stage, probe)
    (out / "stage.txt").write_text(stage + "\n")
    script = f"""set -eu
umask 077
cat > kit.tar
echo '{probe.digest}  kit.tar' | sha256sum -c - >&2
tar -xf kit.tar
rc=0
{probe.invoke}
echo "$rc" > probe.exit.tmp
mv probe.exit.tmp probe.exit"""
    with kit.open("rb") as src:
        remote(stage, "{\n" + script + "\n}", probe, stdin=src)


def inventory(stage, probe):
    # A completed holder writes probe.exit last. No result is removed on an
    # interrupted run or when the remote inventory cannot be read completely.
    command = ("set -eu; test -f probe.exit; for f in " + " ".join(probe.files) +
               '; do if test -f "$f"; then sha256sum "$f"; fi; done')
    raw = remote(stage, "{ " + command + "; }", probe, capture_output=True).stdout
    entries = {}
    for line in raw.decode("ascii").splitlines():
        sha, name = line.split("  ")
        if not re.fullmatch("[0-9a-f]{64}", sha) or name not in probe.files or name in entries:
            raise ValueError("invalid remote inventory")
        entries[name] = sha
    if "probe.exit" not in entries:
        raise ValueError("missing completion status")
    return entries


def verify(out, entries, probe):
    for name, sha in entries.items():
        if digest((out / name).read_bytes()) != sha:
            raise ValueError(f"local copy differs for {name}")
    status = (out / "probe.exit").read_text().strip()
    if not re.fullmatch(r"[0-9]{1,3}", status) or int(status) > 255:
        raise ValueError("invalid probe status")
    if int(status) == 0:
        if set(entries) != set(probe.files):
            raise ValueError("incomplete successful probe")
    if int(status) == 0 and probe.stage_prefix == CHAT.stage_prefix:
        if (out / "results/service.before").read_bytes() != (out / "results/service.after").read_bytes():
            raise ValueError("voice service changed")
        report = (out / "results/report.txt").read_text()
        for arm in (0, 1):
            if len(re.findall(rf"^enabled={arm} scored=50 ", report, re.MULTILINE)) != 1:
                raise ValueError("incomplete chat summary")
        for n in range(1, 5):
            rows = (out / f"results/{n}.rows").read_text().splitlines()
            if sum(row.startswith("http_tail_row ") for row in rows) != 26:
                raise ValueError("incomplete chat acknowledgements")
    elif int(status) == 0:
        rows = (out / "results/rows.txt").read_bytes().splitlines()
        report = json.loads((out / "results/report.json").read_bytes())
        if len(rows) != 42 or report["pairs"] != 20 or report["excluded_warmup_pairs"] != 1:
            raise ValueError("inconsistent successful result")
        if probe.stage_prefix == PREPARED.stage_prefix and (
            any(len(row.split()) != 11 for row in rows)
            or set(report.get("dialogue_opening", {})) != {"transport", "upgrade", "after_ready"}
        ):
            raise ValueError("missing prepared-transport results")
    return int(status)


def collect(stage, out, probe):
    entries = inventory(stage, probe)
    for name, sha in entries.items():
        data = remote(stage, "cat " + name, probe, capture_output=True).stdout
        if digest(data) != sha:
            raise ValueError(f"incomplete transfer for {name}")
        dst = out / name
        dst.parent.mkdir(exist_ok=True)
        # Retry after an interrupted local write without replacing a verified copy.
        if dst.exists():
            if digest(dst.read_bytes()) != sha:
                raise ValueError(f"existing file differs for {name}")
            continue
        tmp = dst.with_suffix(dst.suffix + ".transfer")
        tmp.write_bytes(data)
        os.replace(tmp, dst)
    status = verify(out, entries, probe)
    (out / "verified.json").write_text(json.dumps(entries, sort_keys=True) + "\n")
    print(f"Verified {len(entries)} files on the Mac. Probe exit {status}. Remote copy retained.")
    return status


def finish(stage, out, probe):
    entries = inventory(stage, probe)
    if json.loads((out / "verified.json").read_bytes()) != entries:
        raise ValueError("local receipt differs from remote inventory")
    status = verify(out, entries, probe)
    # Name every file individually. Unknown files survive and make rmdir fail.
    cmd = ("set -eu; rm -f " + " ".join(entries) +
           " kit.tar lamp-voice " + " ".join(probe.kit_files) + "; "
           "if test -d results; then rmdir results; fi; cd /; rmdir " + stage)
    remote(stage, "{ " + cmd + "; }", probe)
    return status


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe", choices=("speech", "speech-prepared", "chat"), default="speech")
    subs = parser.add_subparsers(dest="action", required=True)
    start = subs.add_parser("run")
    start.add_argument("kit", type=Path)
    for sub in (start, subs.add_parser("collect"), subs.add_parser("finish")):
        sub.add_argument("out", type=Path)
    args = parser.parse_args()
    probe = {"speech": SPEECH, "speech-prepared": PREPARED, "chat": CHAT}[args.probe]
    os.umask(0o077)
    if args.action == "run":
        run(args.kit, args.out, probe)
    stage = (args.out / "stage.txt").read_text().strip()
    if args.action == "finish":
        return finish(stage, args.out, probe)
    return collect(stage, args.out, probe)


if __name__ == "__main__":
    sys.exit(main())
