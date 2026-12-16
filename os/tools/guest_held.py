"""Exceptional rollback on a marked synthetic guest. Never retry a held job."""
from contextlib import closing, contextmanager, nullcontext
import ctypes
import hashlib
import json
import os
from pathlib import Path
import select
import shutil
import signal
import sqlite3
import stat
import struct
import subprocess
import tempfile
import time

import guest_cuts as cuts
import guest_faults as faults
import guest_migration as guest
from guest_migration import require

OLD = Path("/var/lib/lampos-memory")
LIVE = Path("/var/lib/pai-memory")
DB = "memory-days.sqlite3"
UNIT = "lamp-memory.service"
HELD = guest.RECORDS / "migration-held.json"


def fixture(root, person, insert):
    db = root / DB
    require(db.resolve(strict=True) == db and db.is_file(), "unexpected fixture store")
    with closing(sqlite3.connect(db.as_uri() + "?mode=rw", uri=True)) as con, con:
        statement = "INSERT INTO people(person) VALUES (?)" if insert else "DELETE FROM people WHERE person=?"
        require(con.execute(statement, (person,)).rowcount == 1, "missing synthetic person")


def present(root, person, scratch="/run"):
    # Query a disposable copy so verification cannot change either store.
    with tempfile.TemporaryDirectory(dir=scratch) as folder:
        for suffix in ("", "-wal", "-journal"):
            path = root / (DB + suffix)
            if not suffix or path.exists():
                require(path.resolve(strict=True) == path and path.is_file(), "unexpected database")
                shutil.copyfile(path, Path(folder) / path.name)
        with closing(sqlite3.connect(Path(folder) / DB)) as con:
            require(con.execute("PRAGMA integrity_check").fetchall() == [("ok",)], "bad store")
            return con.execute("SELECT 1 FROM people WHERE person=?", (person,)).fetchone() is not None


def snapshot(root):
    require(root.resolve(strict=True) == root and root.is_dir(), "missing memory root")
    files = {}

    def visit(path):
        mode = path.lstat().st_mode
        name = str(path.relative_to(root))
        if stat.S_ISDIR(mode):
            files[name] = None
            for child in path.iterdir():
                visit(child)
        elif stat.S_ISREG(mode):
            digest = hashlib.sha256()
            with path.open("rb") as stream:
                for block in iter(lambda: stream.read(1024 * 1024), b""):
                    digest.update(block)
            files[name] = digest.hexdigest()
        else:
            raise ValueError("unexpected memory entry")

    visit(root)
    require(DB in files, "missing memory database")
    return files


def light_sample():
    path = Path("/run/lampos-bus/light/state/latest")
    with path.open("rb") as stream:
        data = stream.read(60001)
    require(len(data) <= 60000, "oversized bus sample")
    header, state = map(json.loads, data.split(b"\n", 1))
    require(header["topic"] == "light/state" and header["source"] == "ring"
            and header["kind"] == "latest" and header["enc"] == "json"
            and type(header["seq"]) is int and header["seq"] > 0
            and 0 <= time.time_ns() // 1000000 - header["at_unix_ms"] <= 3000
            and type(state["on"]) is bool and isinstance(state["colour"], str)
            and type(state["level"]) is int, "invalid ring sample")
    return header["boot"], header["seq"]


def live_parts():
    # The ring runs inside Voice. An active unit alone cannot prove its
    # one-second heartbeat is advancing. A deliberately dark ring is valid.
    boot, first = light_sample()
    deadline = time.monotonic() + 3
    light = False
    while time.monotonic() < deadline:
        time.sleep(0.1)
        current, seq = light_sample()
        if current == boot and seq > first:
            light = True
            break
    parts = dict(light=light)
    for name in ("voice", "expression", "body"):
        state = subprocess.run(["systemctl", "is-active", f"lamp-{name}.service"],
                               capture_output=True, timeout=15)
        parts[name] = state.returncode == 0 and state.stdout.strip() == b"active"
    return parts


def reported():
    receipt = guest.read(HELD)
    health = subprocess.run([str(guest.UPDATER), "migration-health"], capture_output=True, timeout=30)
    require(health.returncode == 1, "unexpected health exit")
    report = json.loads(health.stdout)
    require(report["status"] == "held" and not os.path.lexists(guest.RECORDS / cuts.ACTIVE),
            "not held")
    for obj in (receipt, report):
        require(obj["automatic_retry"] is False and isinstance(obj["held_units"], list)
                and UNIT in obj["held_units"] and isinstance(obj["failure"], str)
                and obj["failure"].strip(), "unreported hold")
    for unit in (UNIT, "pai-memory.service"):
        state = subprocess.run(["systemctl", "is-active", unit], capture_output=True, timeout=15)
        require(state.returncode in (3, 4) and state.stdout.strip() in (b"inactive", b"failed"),
                "memory writer not stopped")


@contextmanager
def limited_space():
    # Leave space for a held receipt but less than the two 4 MiB journals
    # required by reverse::begin_return. Never alter reserved blocks.
    root = guest.RECORDS
    fs = os.statvfs(root)
    size = fs.f_bavail * fs.f_frsize - 6 * 1024**2
    require(root.resolve(strict=True) == root and root.stat().st_dev == Path("/").stat().st_dev
            and 0 < size <= 16 * 1024**3, "outside clone budget")
    with tempfile.TemporaryFile(dir=root) as out:
        os.posix_fallocate(out.fileno(), 0, size)
        fs = os.statvfs(root)
        require(0 < fs.f_bavail * fs.f_frsize < 8 * 1024**2, "space not constrained")
        yield


def stop_fenced(proc, fd):
    # After republication, restore_state reads the journal before fencing.
    # reverse::run reads it again after systemd has stopped both generations.
    # Do not confuse a preflight refusal with a failed copy-back.
    fence = Path("/etc/systemd/system/.lampos-rename-fence")
    journal = guest.RECORDS / cuts.DATA
    libc = ctypes.CDLL(None, use_errno=True)
    watch = libc.inotify_init1(os.O_CLOEXEC | os.O_NONBLOCK)
    require(watch >= 0, "cannot watch reverse journal")
    try:
        wd = libc.inotify_add_watch(watch, os.fsencode(journal), 0x20)
        require(wd > 0, "no open watch")
        deadline = time.monotonic() + 180
        proc.send_signal(signal.SIGCONT)
        while True:
            require(proc.poll() is None and time.monotonic() < deadline, "missed reverse read")
            if not select.select([watch], [], [], 0.25)[0]:
                continue
            raw = os.read(watch, 65536)
            require(raw == struct.pack("=iIII", wd, 0x20, 0, 0), "ambiguous reverse read")
            if fence.is_file():
                break
        proc.send_signal(signal.SIGSTOP)
        _, status = os.waitpid(proc.pid, os.WUNTRACED)
        if not os.WIFSTOPPED(status):
            proc.returncode = os.waitstatus_to_exitcode(status)
            raise ValueError("reverse exited before fault")
        require(not cuts.changes(fd) and guest.read(journal)["phase"] == "Committed"
                and fence.is_file(), "past reverse boundary")
        for unit in (UNIT, "pai-memory.service"):
            state = subprocess.run(["systemctl", "is-active", unit], capture_output=True, timeout=15)
            require(state.returncode in (3, 4) and state.stdout.strip() == b"inactive",
                    "unfenced memory service")
    finally:
        os.close(watch)


def attempt(command, identity, manifest, fields, fault):
    pin, prior, target = identity
    require(not os.path.lexists(HELD), "stale hold")
    person = "cut-" + fields["nonce"][:16]
    fixture(OLD, person, True)
    subprocess.run(command, check=True, timeout=1800, stdout=subprocess.DEVNULL,
                   stderr=subprocess.DEVNULL)
    require(guest.committed(manifest, pin) == prior, "wrong predecessor")
    fixture(LIVE, person, False)
    require(present(OLD, person) and not present(LIVE, person), "forget not exercised")
    undo = [str(guest.UPDATER), "migrate-back", "--release-sha256", pin]
    with cuts.child(undo) as (proc, fd):
        steps = ["republished"]
        if fault == "changed":
            steps.append("copyback")
        cuts.stop_at(proc, fd, steps, identity, True)
        if fault == "changed":
            # Change the source only after the updater has sealed its bytes.
            fixture(LIVE, "new-" + fields["nonce"][:16], True)
        else:
            stop_fenced(proc, fd)
        before = snapshot(OLD), snapshot(LIVE)
        cuts.event("boundary", **fields)
        guard = {"changed": nullcontext, "space": limited_space,
                 "unreadable": lambda: faults.damaged("republished", target["sequence"])}[fault]
        with guard() as verify:
            proc.send_signal(signal.SIGCONT)
            status = proc.wait(timeout=1800)
            if verify:
                verify()
        require(status > 0, "rollback unexpectedly completed")
        reported()
        require(before == (snapshot(OLD), snapshot(LIVE)), "held files changed")
        require(present(OLD, person) and not present(LIVE, person), "forgotten person restored")
        cuts.event("held", **fields, status=status, parts=live_parts(), product=cuts.product(), reported=True,
                   stopped=True, preserved=True, forgotten=True, automatic_retry=False)
