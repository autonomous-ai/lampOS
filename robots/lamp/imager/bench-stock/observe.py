"""Verify stock skills and seed only an empty, synthetic Bookworm guest."""
import hashlib
import json
import os
from pathlib import Path
import platform
import pwd
import socket
import shutil
import subprocess
import sys
import time

LIB = Path("/var/lib")
SEED = Path("/media/seed")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def skills(root, bundle, state, prefix):
    folder = f"/var/lib/{prefix}/skills/"
    files = bundle["files"]
    require(bundle["format"] == "lampos-skills/1" and files, "invalid skill bundle")
    seen = set()
    for item in files:
        name = folder + item["path"]
        path = root / name[1:]
        require(path.resolve() == path and path.is_file() and name not in seen,
                "unexpected skill path")
        digest = hashlib.sha256(item["text"].encode()).hexdigest()
        require(hashlib.sha256(path.read_bytes()).hexdigest() == digest,
                "installed skill content differs")
        require(state["settings"].get(name) == digest, "skill receipt differs")
        seen.add(name)
    print("skill files and receipts", len(seen))


def seed(lib, source):
    memory, eyes = lib / "lampos-memory", lib / "lampos-eyes"
    for folder in (memory, eyes):
        require(not folder.is_symlink() and (not folder.exists() or not any(folder.iterdir())),
                "expected empty synthetic stores")
    for folder in (memory, eyes):
        folder.mkdir(mode=0o700, exist_ok=True)
    for folder, name in ((memory, "memory-days.sqlite3"), (eyes, "people.json")):
        src = source / name
        dst = folder / name
        with src.open("rb") as inp, dst.open("xb") as out:
            shutil.copyfileobj(inp, out)
        require(hashlib.sha256(dst.read_bytes()).digest() == hashlib.sha256(src.read_bytes()).digest(),
                "fixture copy differs")


def active(unit):
    return subprocess.run(["systemctl", "is-active", "--quiet", unit]).returncode == 0


def start_memory():
    unit = "lamp-memory.service"
    endpoint = Path("/run/lampos-memory/memory.sock")
    require(not os.path.lexists(endpoint), "stale memory socket")
    subprocess.run(["systemctl", "start", unit], check=True)
    try:
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            if endpoint.is_socket() and active(unit):
                return
            time.sleep(0.1)
        raise ValueError("memory did not open its socket")
    finally:
        subprocess.run(["systemctl", "stop", unit], check=True)


# These two image scripts remove their own files once the root fills the disk.
# The builder expanded the partition clone before the first guest boot.
RESIZE = {
    "lamp-resize-once": (
        "ede7df47cf064f5fb8600df584c44a1ecd57b203bb2fea8fec4630b54f94e49b",
        "ef63b306c89de720339e9c7f7b1000e8a200b6e8ec710f68dcd042f57893b6e9"),
    "resize-once": (
        "38eeb4c27d32b33703724f153206bfa2884b300b02109e4dc3ba57d91500d825",
        "41a81239806a06dfd8f13d599fcc3089cca3bdeb859a9fed15fd0e024ef2d8f1"),
}
# Synthetic measurement from os/deploy/factory/steps-test.sh.
POSES = ('BODY_POSES="--home 1774,2054,2033 --folded-arm 2049,2047 '
         '--stand 1772,2054,2033,2657,2602 --pitch-window 1740,2030 --torque on"\n')


def expanded(superblock, size):
    import struct
    blocks = (struct.unpack_from("<I", superblock, 336)[0] << 32) + struct.unpack_from(
        "<I", superblock, 4)[0]
    require(superblock[56:58] == b"\x53\xef" and struct.unpack_from("<I", superblock, 24)[0] == 2
            and blocks * 4096 == size and size >= 32 * 1024**3, "expected expanded ext4")


def first_boot(root):
    config = root / "etc/lampOS"
    require(config.resolve(strict=True) == config and
            all(not os.path.lexists(config / name) for name in ("body", "policy")),
            "expected clean Body and Policy settings")
    files = []
    for name, pins in RESIZE.items():
        unit = root / "etc/systemd/system" / (name + ".service")
        script = root / "usr/local/bin" / name
        link = unit.parent / "multi-user.target.wants" / unit.name
        require(link.parent.resolve(strict=True) == link.parent and
                os.readlink(link) == "/etc/systemd/system/" + unit.name, "wrong resize link")
        for path, pin in zip((unit, script), pins):
            require(path.resolve(strict=True) == path and path.is_file() and path.stat().st_nlink == 1
                    and hashlib.sha256(path.read_bytes()).hexdigest() == pin, "wrong resize file")
        files.extend((link, unit, script))
    for path in files:
        path.unlink()
    for name in ("body", "policy"):
        (config / name).mkdir()
        (config / name).chmod(0o755)
    body = config / "body/lamp.env"
    with body.open("x") as out:
        out.write(POSES)
    body.chmod(0o644)
    with (config / "policy/jev.key").open("x") as out:
        os.fchmod(out.fileno(), 0o600)
        out.write(os.urandom(32).hex())
    print("expanded root, factory test poses and disposable Policy key prepared")


def configure_guest():
    disk = Path("/dev/vda")
    require(os.geteuid() == 0 and disk.is_block_device() and disk.stat().st_rdev == Path("/").stat().st_dev
            and not os.path.lexists("/dev/ttyACM0") and set(os.sched_getaffinity(0)) >= set(range(8)),
            "expected isolated eight-CPU virtio guest without motors")
    with disk.open("rb") as device:
        device.seek(1024)
        expanded(device.read(1024), device.seek(0, os.SEEK_END))
    first_boot(Path("/"))


def main(mode):
    require(mode in ("seed", "seed-lamp", "boot", "switched"), "unknown observer phase")
    require(platform.machine() == "aarch64" and socket.gethostname() == "lamp-f3a7"
            and set(os.listdir("/sys/class/net")) == {"lo"}
            and not Path("/sys/fs/selinux/enforce").exists(), "wrong observer")
    subprocess.run(["systemd-detect-virt", "--vm", "--quiet"], check=True)
    require(platform.freedesktop_os_release()["VERSION_CODENAME"] == "bookworm"
            and subprocess.check_output(["systemctl", "--version"]).startswith(b"systemd 252 "),
            "expected Bookworm systemd 252")
    require(subprocess.check_output(["findmnt", "-no", "FSTYPE", "-T", "/var/lib"]).strip()
            == b"ext4", "expected ext4")
    state = json.loads((LIB / "lampos-update/state.json").read_bytes())
    switched = mode == "switched"
    channel = Path("/opt/pai-bench/build") if switched else SEED
    identity = (channel / "identity").read_text().split() if not switched else None
    if switched:
        import base64
        release = json.loads((channel / "lampos-manifest.json").read_bytes())
        manifest = json.loads(base64.b64decode(release["manifest"], validate=True))
        require(state["installed"] == {k: manifest[k] for k in ("sequence", "commit")},
                "unexpected installed candidate")
        row, = [f for f in manifest["files"] if f["name"] == "lamp-product-skills"]
        require(hashlib.sha256((channel / row["name"]).read_bytes()).hexdigest() == row["sha256"],
                "candidate skill bundle differs")
    else:
        subprocess.run(["sha256sum", "-c", "--quiet", "stock.sha256"], cwd=SEED, check=True)
        require(identity[0] in ("21233", "21434") and
                state["installed"] == dict(sequence=int(identity[0]), commit=identity[1]),
                "unexpected stock release")
    skills(Path("/"), json.loads((channel / "lamp-product-skills").read_bytes()),
           state, "pai" if switched else "lampOS")
    if mode in ("boot", "switched"):
        name = "pai" if switched else "lamp"
        target = "pai.target" if switched else "lampos.target"
        for unit in (target, name+"-health.service", name+"-schedule.service"):
            require(active(unit), f"{unit} inactive")
        require(Path(f"/run/{target[:-7]}-schedule/call.sock").is_socket(), "no Schedule socket")
        print("boot services active", target)
        return
    require(Path("/opt/pai-bench/receipt.json").stat().st_size > 0, "missing bench receipt")
    marker = LIB / "lampos-setup/done"
    require(not os.path.lexists(marker) and not Path("/root/proof-initialized").exists(),
            "not a fresh guest")
    for unit in ("lampos.target", "lampos-setup-done.path", "lamp-memory.service",
                 "lamp-eyes.service", "lamp-update.service"):
        require(not active(unit), f"{unit} must be idle before seeding")
    os.umask(0o077)
    if mode == "seed-lamp":
        configure_guest()
    seed(LIB, SEED)
    for part, user in (("memory", "lampos-memory"), ("eyes", "lampos")):
        folder = LIB / ("lampos-" + part)
        owner = pwd.getpwnam(user)
        folder.chmod(0o700)
        for path in [folder, *folder.iterdir()]:
            os.chown(path, owner.pw_uid, owner.pw_gid, follow_symlinks=False)
    if not marker.parent.exists():
        marker.parent.mkdir(mode=0o755)
        marker.parent.chmod(0o755)
    with marker.open("x") as f:
        f.write("done")
    start_memory()
    print("synthetic fixture created, capture baseline before normal boot")


if __name__ == "__main__":
    main(*sys.argv[1:])
