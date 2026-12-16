"""Run only inside a throwaway ARM64 systemd guest, with no external network."""
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import time

ROOT = Path("/smoke")
PRODUCT = ROOT / "product"
DAEMONS = """actions control expression health memory mood npu
policy schedule seen skills tasks update world""".split()
ONESHOTS = "apps-folders apps-start region".split()
# addons and peek are disabled without owner drop-ins. play is a compatibility stub.
CLEAN_EXIT = {"addons", "peek", "play"}
RECOVERY = {"update", "update-apply", "update-back"}
UPDATE_ROOT = Path("/opt/lampOS/update")
UPDATE_KEY = Path("/etc/lampOS/update/key.pub")
EXCLUDED = {
    "air": "I2C air sensor on bus 0",
    "air-clock": "sets the board I2C clock",
    "body": "calibrated servo poses and /dev/ttyACM0",
    "body-port": "configures the board serial port",
    "controls": "GPIO privacy switch and touch pads",
    "ears": "ALSA microphone array",
    "eyes": "USB camera and vision models",
    "name": "mic2 and wake models",
    "voice": "ALSA capture, playback and provisioned voice",
    "waking": "boot LED ring",
    "bridge": "developer kit only, no developer drop-in",
    "cloud": "paired backend, voice credential and installed build state",
    "services": "paired backend and voice credential",
    "phonon": "owner-provided phonon.voice",
    "setup": "unpaired boot only, requires setup and reset plans",
    "setup-recover": "provisioned Wi-Fi hotspot",
    "setup-reset": "device-specific reset plan",
    "setup-wifi-restore": "saved WLAN configuration",
    "records": "requires a real voice service invocation ID even when inactive",
    "selftest": "first-boot board diagnostic waits for voice and reads /dev/kmsg",
    "update-apply": "requires a staged update transaction",
    "update-back": "requires a rollback transaction",
    "app@": "requires an installed app instance",
    "app-net@": "requires an installed network app instance",
}
SUFFIXES = {".service", ".socket", ".target", ".timer", ".path", ".slice"}


def prefix(product):
    return "pai" if (product / "pai-npu.service").is_file() else "lamp"


def binary_path(name, layout):
    if name == "lamp-update":
        return UPDATE_ROOT / "current" / name
    if name in ("schedule_check", "replay_cost"):
        return None
    family, _, part = name.partition("-")
    if family != layout or part == "update" or not re.fullmatch("[a-z0-9-]+", part):
        raise ValueError(f"unexpected smoke binary {name}")
    root = "/opt/pai" if layout == "pai" else "/opt/lampOS"
    return Path(root) / part / "current" / name


def inventory(product):
    layout = prefix(product)

    def service(name):
        family = "lamp" if name in RECOVERY else layout
        return f"{family}-{name}.service"

    units = {p.name for p in product.iterdir() if p.suffix in SUFFIXES}
    sockets = sorted(u for u in units if u.endswith(".socket"))
    skip = {service(name): why for name, why in EXCLUDED.items()}
    for sock in sockets:
        skip[sock.replace(".socket", "@.service")] = f"accepted connection on {sock}"
    for unit in units:
        if unit.endswith((".timer", ".path")):
            skip[unit] = "activation trigger, no persistent process"
    services = [service(s) for s in DAEMONS]
    once = [service(s) for s in ONESHOTS] + sorted(map(service, CLEAN_EXIT))
    expected = set(services + once) | set(skip)
    actual = {u for u in units if u.endswith((".service", ".timer", ".path"))}
    if actual != expected:
        raise ValueError(f"review unit classification: {sorted(actual ^ expected)}")
    return services, once, sockets, skip


def run(*args):
    subprocess.run(args, check=True, timeout=60)


def put(src, dest, mode=0o644):
    dest = Path(dest)
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dest)
    dest.chmod(mode)


def install():
    if (os.uname().machine != "aarch64" or Path("/proc/1/comm").read_text().strip() != "systemd"
            or Path("/run/systemd/container").read_text().strip() != "systemd-nspawn"
            or os.listdir("/sys/class/net") != ["lo"] or Path("/opt/lampOS").exists()
            or Path("/opt/pai").exists() or UPDATE_KEY.exists()):
        raise RuntimeError("requires a fresh isolated ARM64 nspawn guest")
    layout = prefix(PRODUCT)
    account = "pai" if layout == "pai" else "lampos"
    setup = Path(f"/var/lib/{account}-setup")
    bus = f"/run/{account}-bus"
    setting = "PAI" if layout == "pai" else "LAMP"
    for user in (account, account + "-memory"):
        run("useradd", "--system", "--user-group", "--no-create-home", user)
    for path in PRODUCT.iterdir():
        if path.suffix in SUFFIXES:
            put(path, Path("/etc/systemd/system") / path.name)
    tmpfiles = f"{account}.conf"
    put(PRODUCT / tmpfiles, f"/etc/tmpfiles.d/{tmpfiles}")
    run("systemd-tmpfiles", "--create", f"/etc/tmpfiles.d/{tmpfiles}")
    run("install", "-d", "-o", account, "-g", account, "-m", "0700", setup)
    (setup / "done").touch()
    etc = Path("/etc/pai" if layout == "pai" else "/etc/lampOS")
    for name in ("expression", "controls", "controls-pins", "records"):
        folder = etc if name == "records" else etc / name.split("-")[0]
        put(PRODUCT / "settings" / f"{name}.json", folder / f"{name}.json")
    (etc / "zone.env").write_text(f"{setting}_ZONE=UTC\n{setting}_UTC_OFFSET_MINUTES=0\n")
    (etc / "policy").mkdir()
    (etc / "policy/jev.key").write_text("offline-smoke\n")
    put(PRODUCT / "settings/var/lib/lampOS/skills/store-key.pub", etc / "skills/store-key.pub")
    # Offline fixture only. No production key or network is available to the updater.
    UPDATE_KEY.parent.mkdir(parents=True)
    UPDATE_KEY.write_text("A" * 43 + "=\n")
    bins = ROOT / "bin"
    for line in (bins / "SHA256SUMS").read_text().splitlines():
        digest, name = line.split()
        dest = binary_path(name, layout)
        if dest is None:
            continue
        binary = bins / name
        with binary.open("rb") as f:
            if hashlib.file_digest(f, "sha256").hexdigest() != digest:
                raise ValueError(f"bad artifact digest for {name}")
        put(binary, dest, 0o755)
    run("systemctl", "daemon-reload")
    # A container can silently lack mount isolation. Prove the original
    # read-only failure would be visible here before trusting any passes.
    probe = ["systemd-run", "--quiet", "--wait", "--pipe", "-p", f"User={account}",
             "-p", "ProtectSystem=strict"]
    run(*probe, "/usr/bin/test", "!", "-w", bus)
    run(*probe, "-p", f"ReadWritePaths={bus}",
        "/usr/bin/test", "-w", bus)


def snapshot(names):
    fields = "Id,ActiveState,SubState,MainPID,NRestarts,InvocationID,Result,ConditionResult"
    fields += ",ExecMainCode,ExecMainStatus,ExecMainStartTimestampMonotonic"
    out = subprocess.check_output(["systemctl", "show", "--property=" + fields, *names],
                                  text=True, timeout=10)
    rows = [dict(line.split("=", 1) for line in block.splitlines())
            for block in out.strip().split("\n\n")]
    return {row["Id"]: row for row in rows}


def healthy(name, row, first):
    if row.get("ActiveState") != "active" or row.get("Result") != "success":
        return False
    if name.endswith(".socket"):
        return row.get("SubState") == "listening"
    return (row.get("SubState") == "running" and row.get("NRestarts") == "0"
            and int(row.get("MainPID", "0")) > 0 and row.get("InvocationID")
            and all(row[k] == first.get(k) for k in ("MainPID", "InvocationID")))


def monitor(names):
    baseline = snapshot(names)
    failed = set()
    deadline = time.monotonic() + 30
    rows = baseline
    while True:
        for name in names:
            if name not in failed and not healthy(name, rows.get(name, {}), baseline.get(name, {})):
                print("FAIL", name, rows.get(name), flush=True)
                failed.add(name)
        if time.monotonic() >= deadline:
            break
        time.sleep(1)
        rows = snapshot(names)
    for name in sorted(set(names) - failed):
        print("PASS", name, "30 s", rows[name].get("MainPID", "listening"))
    return failed


def completed(row):
    return (row.get("ConditionResult") == "yes" and row.get("Result") == "success"
            and row.get("NRestarts") == "0" and row.get("ExecMainCode") == "1"
            and row.get("ExecMainStatus") == "0"
            and int(row.get("ExecMainStartTimestampMonotonic", "0")) > 0)


def main():
    services, once, sockets, skip = inventory(PRODUCT)
    for name, reason in sorted(skip.items()):
        print("EXCLUDED", name, reason)
    install()
    run("systemctl", "start", *sockets)
    failed = set()
    # Folders must exist before apps-start evaluates its conditions.
    for unit in once:
        args = ["systemctl", "start"]
        clean_exit = unit.partition("-")[2].removesuffix(".service") in CLEAN_EXIT
        if clean_exit:
            args.append("--wait")
        result = subprocess.run([*args, unit], timeout=60)
        row = snapshot([unit])[unit]
        if result.returncode or not completed(row):
            print("FAIL", unit, row)
            failed.add(unit)
        else:
            print("PASS", unit, "expected clean exit" if clean_exit else "oneshot")
    names = sockets + services
    start = subprocess.run(["systemctl", "start", *services], timeout=60)
    failed.update(monitor(names))
    for name in sorted(failed):
        subprocess.run(["journalctl", "-b", "-u", name, "-n", "100", "--no-pager"], timeout=10)
    if failed or start.returncode:
        raise SystemExit("product unit smoke failed")
    (ROOT / "passed").touch(exist_ok=False)


if __name__ == "__main__":
    main()
