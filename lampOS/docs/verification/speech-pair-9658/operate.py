"""Run once, copy again if needed, and remove only verified speech probe results."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

KIT = "0fc8da078f00205616aa266776420ce5e0efe4bbbbe49d0d10e296c11886943d"
STAGE = re.compile(r"/var/lib/9658-speech\.[A-Za-z0-9]{6}")
FILES = ("probe.exit", "results/before.json", "results/after.json",
         "results/rows.txt", "results/report.json")
SSH = ("ssh", "lamp-dbda")
RUN = """
set -eu
umask 077
cat > kit.tar
echo 'KIT_DIGEST  kit.tar' | sha256sum -c - >&2
tar -xf kit.tar
rc=0
python3 -I holder.py --run results >&2 || rc=$?
echo "$rc" > probe.exit.tmp
mv probe.exit.tmp probe.exit
""".replace("KIT_DIGEST", KIT)


def remote(stage, command, **kwargs):
    if not STAGE.fullmatch(stage):
        raise ValueError("unexpected remote staging path")
    return subprocess.run([*SSH, f"cd {stage} && {command}"], check=True, **kwargs)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def run(kit, out):
    if digest(kit.read_bytes()) != KIT:
        raise ValueError("wrong input kit")
    out.mkdir(mode=0o700)
    stage = subprocess.check_output([*SSH, "umask 077; mktemp -d /var/lib/9658-speech.XXXXXX"],
                                    text=True).strip()
    if not STAGE.fullmatch(stage):
        raise ValueError("unexpected remote staging path")
    (out / "stage.txt").write_text(stage + "\n")
    with kit.open("rb") as src:
        remote(stage, "{\n" + RUN + "\n}", stdin=src)


def inventory(stage):
    # A completed holder writes probe.exit last. No result is removed on an
    # interrupted run or when the remote inventory cannot be read completely.
    command = ("set -eu; test -f probe.exit; for f in " + " ".join(FILES) +
               '; do if test -f "$f"; then sha256sum "$f"; fi; done')
    raw = remote(stage, "{ " + command + "; }", capture_output=True).stdout
    entries = {}
    for line in raw.decode("ascii").splitlines():
        sha, name = line.split("  ")
        if not re.fullmatch("[0-9a-f]{64}", sha) or name not in FILES or name in entries:
            raise ValueError("invalid remote inventory")
        entries[name] = sha
    if "probe.exit" not in entries:
        raise ValueError("missing completion status")
    return entries


def verify(out, entries):
    for name, sha in entries.items():
        if digest((out / name).read_bytes()) != sha:
            raise ValueError(f"local copy differs for {name}")
    status = (out / "probe.exit").read_text().strip()
    if not re.fullmatch(r"[0-9]{1,3}", status) or int(status) > 255:
        raise ValueError("invalid probe status")
    if int(status) == 0:
        if set(entries) != set(FILES):
            raise ValueError("incomplete successful probe")
        rows = (out / "results/rows.txt").read_bytes().splitlines()
        report = json.loads((out / "results/report.json").read_bytes())
        if len(rows) != 42 or report["pairs"] != 20 or report["excluded_warmup_pairs"] != 1:
            raise ValueError("inconsistent successful result")
    return int(status)


def collect(stage, out):
    entries = inventory(stage)
    for name, sha in entries.items():
        data = remote(stage, "cat " + name, capture_output=True).stdout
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
    status = verify(out, entries)
    (out / "verified.json").write_text(json.dumps(entries, sort_keys=True) + "\n")
    print(f"Verified {len(entries)} files on the Mac. Probe exit {status}. Remote copy retained.")
    return status


def finish(stage, out):
    entries = inventory(stage)
    if json.loads((out / "verified.json").read_bytes()) != entries:
        raise ValueError("local receipt differs from remote inventory")
    status = verify(out, entries)
    # Name every file individually. Unknown files survive and make rmdir fail.
    cmd = ("set -eu; rm -f " + " ".join(entries) +
           " kit.tar lamp-voice holder.py pins.json; "
           "if test -d results; then rmdir results; fi; cd /; rmdir " + stage)
    remote(stage, "{ " + cmd + "; }")
    return status


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    subs = parser.add_subparsers(dest="action", required=True)
    start = subs.add_parser("run")
    start.add_argument("kit", type=Path)
    for sub in (start, subs.add_parser("collect"), subs.add_parser("finish")):
        sub.add_argument("out", type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    if args.action == "run":
        run(args.kit, args.out)
    stage = (args.out / "stage.txt").read_text().strip()
    if args.action == "finish":
        return finish(stage, args.out)
    return collect(stage, args.out)


if __name__ == "__main__":
    sys.exit(main())
