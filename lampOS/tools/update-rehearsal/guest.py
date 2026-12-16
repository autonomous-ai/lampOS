"""Real signed release pair, inside the throwaway guest only."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

ROOT = Path("/rehearse")
RELEASES = "https://github.com/autonomous-ai/lampOS/releases/download/lampos-lamp-voice-"
STABLE_SHA = "fb9436d3a0d1da29b0cdc93e9a92b80deb99dc29011d94ed7efa63ba24245d28"
RECORDS = Path("/var/lib/lampos-update/state.json")
UPDATE = "/opt/lampOS/update/current/lamp-update"
NPU = "lamp-npu.service"
SERVICES = "actions control expression health memory mood npu schedule seen skills tasks world".split()


def run(*args):
    subprocess.run(args, check=True)


def state():
    saved = json.loads(RECORDS.read_text())
    print("installed", saved["installed"], "refused", saved.get("refused"))
    return saved["installed"]["sequence"]


def walked():
    # Same unpaired "later" choices as update/tests/round/setup_walk.rs.
    steps = ("where_you_sit who_you_are how_you_sound touch privacy giving_way "
             "room_sounds face_expressions preferences").split()
    return {"steps": {name: {"outcome": "later", "at_unix_s": 1} for name in steps}}


def boot_wait(uptime):
    # reset_hold::BOOT_GRACE_S is 180 on 21161. Let the real guard expire.
    return max(0, 181 - uptime)


def switched(n, status, installed, output, pending):
    # When the updater also changes, once execs the new binary. That
    # binary must confirm itself, then report this exact build up to date.
    return status == 0 and installed == n and not pending and (
        f"switched to build {n}; every part is well" in output.splitlines()
        or (f"build {n} runs; lamp-update switches from its build " in output
            and "confirmed: lamp-update runs its new build" in output
            and f"up to date: build {n}" in output.splitlines())
    )


def stage(binary, digest, current):
    if hashlib.sha256(binary.read_bytes()).hexdigest() != digest:
        raise ValueError("candidate digest mismatch")
    if not current.is_symlink():
        raise RuntimeError("expected installed updater symlink")
    folder = current.parent / digest
    folder.mkdir()
    shutil.copy(binary, folder / "lamp-update")
    link = current.with_name("rehearsal-next")
    link.symlink_to(digest)
    link.replace(current)
    if hashlib.sha256((current / "lamp-update").read_bytes()).hexdigest() != digest:
        raise ValueError("wrong staged updater")
    print("Staged updater", digest)


def legacy_feed(binary):
    # Separate root with no product parts. Only the mover should act here.
    root = ROOT / "legacy"
    units = root / "etc/systemd/system"
    units.mkdir(parents=True)
    cdn = "https://cdn.autonomous.ai/lampos/stable/"
    old = "https://github.com/autonomous-ai/lampOS/releases/download/lampos-stable/"
    unit = "lamp-update.service"
    original = (Path("/etc/systemd/system") / unit).read_text()
    if cdn not in original:
        raise ValueError("unexpected baseline service")
    (units / unit).write_text(original.replace(cdn, old))
    drop = units / (unit + ".d") / "zz-cdn-feed.conf"
    args = [binary, "serve", "--apply", "on", "--root", root, "--bus-root", root / "bus",
            "--channel-url", old, "--channel", "lamp-voice", "--lamp", "lamp-7071",
            "--key-file", "/etc/lampOS/update/key.pub"]
    env = dict(os.environ, LAMP_UPDATE_CDN_FEED="off", LAMP_UPDATE_SELF="off")
    with subprocess.Popen(args, env=env) as process:
        try:
            deadline = time.monotonic() + 150
            while process.poll() is None and time.monotonic() < deadline:
                if drop.is_file() and cdn in drop.read_text():
                    argv = Path(f"/proc/{process.pid}/cmdline").read_bytes().split(b"\0")
                    if cdn.encode() in argv and old.encode() not in argv:
                        print("Legacy stable moved and re-executed on CDN")
                        return
                time.sleep(0.25)
            raise RuntimeError("legacy feed failed to move and re-exec")
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()


def main(n):
    if (n not in (21214, 21208) or os.uname().machine != "aarch64"
            or Path("/proc/1/comm").read_text().strip() != "systemd"
            or Path("/run/systemd/container").read_text().strip() != "systemd-nspawn"
            or Path("/opt/lampOS").exists() or not ROOT.is_dir()):
        raise RuntimeError("fresh ARM64 rehearsal guest required")
    start = time.monotonic()
    base = RELEASES + "21161/"
    candidate = RELEASES + str(n) + "/"
    # Image destination for lamp-journal-keep. This is a mandatory
    # ReadWritePaths mount of the unchanged product settings writer.
    Path("/usr/local/libexec").mkdir(mode=0o755, exist_ok=True)
    installer = ROOT / "lamp-update"
    run("curl", "--proto", "=https", "--retry", "3", "-fsSL", base + "lamp-update", "-o", installer)
    if hashlib.sha256(installer.read_bytes()).hexdigest() != STABLE_SHA:
        raise ValueError("stable updater digest mismatch")
    installer.chmod(0o755)
    run(installer, "install", "--channel-url", base, "--channel", "lamp-voice")
    if state() != 21161 or hashlib.sha256(Path(UPDATE).read_bytes()).hexdigest() != STABLE_SHA:
        raise RuntimeError("wrong baseline")
    binary = ROOT / "candidate"
    if binary.exists():
        stage(binary, (ROOT / "digest").read_text().strip(), Path(UPDATE).parent)
        if (ROOT / "check-legacy").exists():
            legacy_feed(binary)
    print("Stable install seconds", round(time.monotonic() - start, 1))
    run("install", "-d", "-o", "lampos", "-g", "lampos", "-m", "0700", "/var/lib/lampos-setup")
    progress = Path("/var/lib/lampOS/voice/onboarding/progress.json")
    progress.parent.mkdir(parents=True, exist_ok=True)
    progress.write_text(json.dumps(walked()))
    Path("/var/lib/lampos-setup/done").touch()
    Path("/etc/lampOS/zone.env").write_text("LAMP_ZONE=UTC\nLAMP_UTC_OFFSET_MINUTES=0\n")
    probe = ["systemd-run", "--quiet", "--wait", "--pipe", "-p", "User=lampos",
             "-p", "ProtectSystem=strict"]
    run(*probe, "/usr/bin/test", "!", "-w", "/run/lampos-bus")
    run(*probe, "-p", "ReadWritePaths=/run/lampos-bus", "/usr/bin/test", "-w", "/run/lampos-bus")
    units = ["lamp-" + name + ".service" for name in SERVICES]
    run("systemctl", "start", "lamp-update-back.timer", *units)
    time.sleep(6)
    wait = boot_wait(float(Path("/proc/uptime").read_text().split()[0]))
    print("Boot grace wait seconds", round(wait, 1))
    time.sleep(wait)
    for unit in units:
        run("systemctl", "is-active", "--quiet", unit)
    print("Active baseline", units)
    before = time.monotonic()
    env = dict(os.environ, LAMP_UPDATE_SELF="on", LAMP_UPDATE_APPLY="on", LAMP_UPDATE_MODELS="on",
               LAMP_BUS_ROOT="/run/lampos-bus")
    args = [UPDATE, "once", "--apply", "on", "--channel-url", candidate, "--channel", "lamp-voice"]
    result = subprocess.run(args, env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    print(result.stdout, "exit", result.returncode, "round seconds", round(time.monotonic()-before, 1))
    installed = state()
    run("systemctl", "show", NPU, "-p", "ActiveState,SubState,MainPID,NRestarts,Result")
    if n == 21214:
        ok = switched(n, result.returncode, installed, result.stdout,
                      RECORDS.with_name("self.json").exists())
        for unit in units:
            run("systemctl", "is-active", "--quiet", unit)
    else:
        ok = (result.returncode == 1 and installed == 21161 and
              any(f"build {n} put back" in line and NPU in line for line in result.stdout.splitlines())
              and "the previous build is well" in result.stdout)
        if ok:
            run("systemctl", "is-active", "--quiet", NPU)
            retry = subprocess.run(args, env=env, capture_output=True, text=True)
            print("same build again", retry.returncode, retry.stdout, retry.stderr)
            ok = (retry.returncode == 1 and f"build {n} was put back on this lamp" in
                  retry.stdout + retry.stderr and state() == 21161)
    if ok:
        (ROOT / "expected").touch()


if __name__ == "__main__":
    try:
        main(int(sys.argv[1]))
    finally:
        if Path("/run/systemd/container").read_text().strip() == "systemd-nspawn":
            subprocess.run(["journalctl", "-b", "-u", NPU, "-u", "lamp-update-apply.service", "-n", "80", "--no-pager"])
