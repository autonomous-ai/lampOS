"""Verify stock skills and seed only an empty, synthetic Bookworm guest."""
import hashlib
import json
import os
from pathlib import Path
import platform
import pwd
import socket
import sqlite3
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


def seed(lib, schema):
    memory, eyes = lib / "lampos-memory", lib / "lampos-eyes"
    for folder in (memory, eyes):
        require(not folder.is_symlink() and (not folder.exists() or not any(folder.iterdir())),
                "expected empty synthetic stores")
    for folder in (memory, eyes):
        folder.mkdir(mode=0o700, exist_ok=True)
    people = [f"p-{i:016x}" for i in range(1, 5)] + ["everyone"]
    db = sqlite3.connect(memory / "memory-days.sqlite3")
    try:
        db.executescript(schema)
        db.executescript("PRAGMA user_version=1; INSERT INTO settings VALUES('import_complete',1);")
        now = int(time.time() * 1000)
        for i, person in enumerate(people):
            db.execute("INSERT INTO people(person,next_id) VALUES(?,?)", (person, 1 if i == 2 else 2))
            if i == 2:
                continue
            text = f"synthetic marker {i}"
            row = db.execute(
                "INSERT INTO entries(person,id,kind,at_unix_ms,day,text,used_unix_ms) "
                "VALUES(?,1,'kept',?,date('now'),?,?)", (person, now, text, now))
            db.execute("INSERT INTO search(rowid,body) VALUES(?,?)", (row.lastrowid, text))
        db.commit()
    finally:
        db.close()
    faces = [dict(name="Test " + name, id=people[i], added_unix_s=now // 1000,
                  prints=[[float(i == j) for j in range(128)]])
             for i, name in enumerate(("Alpha", "Beta", "Gamma"))]
    (eyes / "people.json").write_text(json.dumps(dict(version=1, people=faces)))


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


def main(mode):
    require(mode in ("seed", "boot", "switched"), "unknown observer phase")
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
    if mode != "seed":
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
    seed(LIB, (SEED / "days.sql").read_text())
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
