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
import socket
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


# Match Light::check on both legacy baselines and the renamed build.
COLOURS = ("yellow", "red", "green", "blue", "cyan", "purple", "orange", "pink", "white", "warm")


def light_sample():
    path = Path("/run/lampos-bus/light/state/latest")
    with path.open("rb") as stream:
        data = stream.read(60001)
    require(len(data) <= 60000, "oversized bus sample")
    header, state = map(json.loads, data.split(b"\n", 1))
    require(header["topic"] == "light/state" and header["source"] == "ring"
            and header["kind"] == "latest" and header["enc"] == "json"
            and header["type"] in ("lamp_msgs/Light", "pai_msgs/Light")
            and header["expires_ms"] == 3000
            and type(header["seq"]) is int and header["seq"] > 0
            and type(header["at_us"]) is int and header["at_us"] >= 0
            and 0 <= time.time_ns() // 1000000 - header["at_unix_ms"] <= 3000
            and type(state["on"]) is bool and state["colour"] in COLOURS
            and type(state["level"]) is int and 1 <= state["level"] <= 5, "invalid ring sample")
    return header["boot"], header["seq"], header["at_us"]


def workers():
    result = {}
    for name in ("voice", "expression", "body"):
        state = subprocess.run(["systemctl", "show", f"lamp-{name}.service",
                                "--property=ActiveState,SubState,MainPID"],
                               capture_output=True, text=True, timeout=15, check=True)
        props = dict(line.split("=", 1) for line in state.stdout.splitlines())
        pid = int(props["MainPID"])
        if props["ActiveState"] == "active" and props["SubState"] == "running" and pid > 1:
            result[name] = pid
    return result


def live_parts():
    # The same workers must span two fresh heartbeats, even with the light off.
    initial = workers()
    boot, first, stamp = light_sample()
    deadline = time.monotonic() + 3
    light = False
    while time.monotonic() < deadline:
        time.sleep(0.1)
        current, seq, at = light_sample()
        if current == boot and seq > first and at > stamp:
            light = True
            break
    final = workers()
    return dict(light=light, **{name: name in initial and initial[name] == final.get(name)
                                for name in ("voice", "expression", "body")})


def idle_voice():
    unit = "lamp-voice.service"
    require(faults.command("systemctl", "is-enabled", unit).strip() == b"enabled",
            "voice not enabled")
    state = faults.command("systemctl", "show", unit, "--property=ActiveState,MainPID")
    require(set(state.splitlines()) == {b"ActiveState=inactive", b"MainPID=0"},
            "voice not idle")


def reported(schedule=False):
    receipt = guest.read(HELD)
    health = subprocess.run([str(guest.UPDATER), "migration-health"], capture_output=True, timeout=30)
    require(health.returncode == 1, "unexpected health exit")
    report = json.loads(health.stdout)
    require(report["status"] == "held" and not os.path.lexists(guest.RECORDS / cuts.ACTIVE),
            "not held")
    expected = [UNIT, "lamp-schedule.service"] if schedule else [UNIT]
    for obj in (receipt, report):
        require(obj["automatic_retry"] is False and isinstance(obj["held_units"], list)
                and all(unit in obj["held_units"] for unit in expected) and isinstance(obj["failure"], str)
                and obj["failure"].strip(), "unreported hold")
    for unit in expected + [name.replace("lamp-", "pai-", 1) for name in expected]:
        state = subprocess.run(["systemctl", "is-active", unit], capture_output=True, timeout=15)
        require(state.returncode in (3, 4) and state.stdout.strip() in (b"inactive", b"failed"),
                "held writer not stopped")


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


SCHEDULE = Path("/var/lib/pai-schedule/store/schedule.sqlite3")
RESERVE = guest.RECORDS / ".migration-reserve"


def schedule_call(request):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as stream:
        stream.settimeout(5)
        stream.connect("/run/pai-schedule/call.sock")
        stream.sendall(json.dumps(request).encode() + b"\n")
        with stream.makefile("rb") as response:
            line = response.readline(8193)
    require(line.endswith(b"\n") and len(line) <= 8192, "bad schedule reply")
    result = json.loads(line)
    require(result["ok"] is True, "schedule refused fixture")
    return result


def add_reminder(nonce):
    state = schedule_call(dict(op="status"))
    guard = dict(store_id=state["store_id"], revision=state["revision"], request_id=nonce)
    result = schedule_call(dict(op="set", guard=guard, text="Synthetic recovery reminder",
                                when=dict(kind="at", day="tomorrow", time="12:00", zone="UTC")))
    require(result["store_id"] == state["store_id"] and result["revision"] > state["revision"],
            "missing durable reminder")


def reminder_proof(nonce, source=SCHEDULE, scratch="/run"):
    with tempfile.TemporaryDirectory(dir=scratch) as folder:
        db = Path(folder) / source.name
        for suffix in ("", "-wal", "-journal"):
            part = source.with_name(source.name + suffix)
            if not suffix or part.exists():
                require(part.resolve(strict=True) == part and part.is_file(), "bad schedule store")
                shutil.copyfile(part, db.with_name(db.name + suffix))
        with closing(sqlite3.connect(db)) as con:
            require(con.execute("PRAGMA integrity_check").fetchall() == [("ok",)], "bad schedule")
            raw, = con.execute("SELECT snapshot FROM state WHERE singleton=1").fetchone()
        items = [item for item in json.loads(raw)["items"] if item["request_id"] == nonce]
        require(len(items) == 1 and items[0]["text"] == "Synthetic recovery reminder",
                "post-switch reminder missing")
        return guest.sha(json.dumps(items[0], sort_keys=True).encode())


def evidence(nonce, trees, reminder):
    # Compare again across a cold boot without exposing paths or the receipt.
    proof = guest.sha(json.dumps([nonce, trees, reminder, guest.digest(HELD)], sort_keys=True).encode())
    return dict(proof=proof, boot=boot_id(), reminder=True)


def boot_id():
    return Path("/proc/sys/kernel/random/boot_id").read_text().strip().replace("-", "")


def kept_proof(pin, nonce):
    prior = guest.outcome(cuts.KEPT, pin)
    state = guest.read(guest.RECORDS / cuts.STATE)
    data = guest.read(guest.RECORDS / cuts.DATA)
    require(state["previous"] == prior and data["phase"] == "Committed"
            and data["sequence"] == state["installed"]["sequence"]
            and not any(os.path.lexists(guest.RECORDS / name)
                        for name in (cuts.UNDONE, HELD.name)), "undo or hold observed")
    digest = guest.sha(json.dumps([nonce, guest.digest(guest.RECORDS / cuts.KEPT),
                                   state["installed"], reminder_proof(nonce)],
                                  sort_keys=True).encode())
    return dict(boot=boot_id(), proof=digest, baseline=prior["sequence"],
                product=cuts.product(), sequence=data["sequence"])


def before_cleanup(pin, nonce, fd):
    require(RESERVE.is_dir(), "reserve cleanup already finished")
    add_reminder(nonce)
    result = kept_proof(pin, nonce)
    require(RESERVE.is_dir() and not cuts.changes(fd), "kept decision changed")
    return dict(result, reserved=True)


def after_cleanup(pin, nonce):
    # Observe production cleanup only. Never ask for migrate-back here.
    for _ in range(180):
        require(not any(os.path.lexists(guest.RECORDS / name)
                        for name in (cuts.ACTIVE, cuts.UNDONE, HELD.name))
                and (guest.RECORDS / cuts.KEPT).is_file(), "kept decision lost")
        if not os.path.lexists(RESERVE):
            return dict(kept_proof(pin, nonce), cleaned=True)
        time.sleep(1)
    raise ValueError("reserve cleanup missing")


def observe(person, schedule=False):
    reported(schedule)
    require(present(OLD, person) and not present(LIVE, person), "forgotten person restored")
    return dict(parts=live_parts(), product=cuts.product(), reported=True, stopped=True,
                preserved=True, forgotten=True, automatic_retry=False)


def reboot(fields, baseline):
    nonce = fields["nonce"]
    observed = observe("cut-" + nonce[:16], schedule=True)
    proof = evidence(nonce, (snapshot(OLD), snapshot(LIVE)), reminder_proof(nonce))
    cuts.event("recover", **fields, **observed, **proof, baseline=baseline, rebooted=True)


def stop_copy(proc, fd, work):
    # Slot 1 is created only after slot 0 was copied and checked. Require
    # another slot still to come so the fault cannot land after staging.
    data = guest.read(guest.RECORDS / cuts.DATA)
    last = work / str(len(data["items"]) - 1)
    require(data["phase"] == "CopyBack" and len(data["items"]) >= 3
            and not os.path.lexists(work), "not a fresh copy-back")
    deadline = time.monotonic() + 180
    proc.send_signal(signal.SIGCONT)
    while not os.path.lexists(work / "1"):
        require(proc.poll() is None and time.monotonic() < deadline, "copy did not start")
        time.sleep(0.001)
    proc.send_signal(signal.SIGSTOP)
    _, status = os.waitpid(proc.pid, os.WUNTRACED)
    if not os.WIFSTOPPED(status):
        proc.returncode = os.waitstatus_to_exitcode(status)
        raise ValueError("copy already exited")
    require(os.path.lexists(work / "0") and not os.path.lexists(last)
            and not cuts.changes(fd), "missed mid-copy fault")


def receipt_written(pin, prior):
    # Read before releasing any test allocation. An old or pending receipt
    # must never be counted as a successful emergency write.
    if not HELD.is_file() or HELD.is_symlink() or os.path.lexists(guest.RECORDS / cuts.ACTIVE):
        return False
    job = guest.read(HELD)
    return (guest.sha(job["release"].encode()) == pin and job["old"]["installed"] == prior
            and job["automatic_retry"] is False and UNIT in job["held_units"]
            and bool(job["failure"]) and not os.path.lexists(RESERVE))


def attempt(command, identity, manifest, fields, fault):
    pin, prior, target = identity
    require(not os.path.lexists(HELD), "stale hold")
    person = "cut-" + fields["nonce"][:16]
    if fault == "idle":
        idle_voice()
    fixture(OLD, person, True)
    subprocess.run(command, check=True, timeout=1800, stdout=subprocess.DEVNULL,
                   stderr=subprocess.DEVNULL)
    require(guest.committed(manifest, pin) == prior, "wrong predecessor")
    if fault == "idle":
        job = guest.read(guest.RECORDS / cuts.KEPT)
        require("lampos.target.wants/lamp-voice.service" in job["baseline"]["enabled"]
                and "lamp-voice.service" not in job["running"], "idle baseline not captured")
        fields["idle_voice"] = True
        fault = "unreadable"
    fixture(LIVE, person, False)
    require(present(OLD, person) and not present(LIVE, person), "forget not exercised")
    exhaust = fault in cuts.EXHAUSTION
    if exhaust:
        add_reminder(fields["nonce"])
    undo = [str(guest.UPDATER), "migrate-back", "--release-sha256", pin]
    with cuts.child(undo) as (proc, fd):
        steps = ["republished"]
        if fault == "changed" or exhaust:
            steps.append("copyback")
        cuts.stop_at(proc, fd, steps, identity, True)
        if fault == "changed":
            # Change the source only after the updater has sealed its bytes.
            fixture(LIVE, "new-" + fields["nonce"][:16], True)
        elif exhaust:
            stop_copy(proc, fd, Path(f"/var/lib/.pai-rename-{target['sequence']}/return"))
        else:
            stop_fenced(proc, fd)
        before = snapshot(OLD), snapshot(LIVE)
        extra = {}
        if exhaust:
            require((RESERVE / "blocks").stat().st_blocks * 512 >= 48 * 1024**2
                    and all((RESERVE / str(i)).is_file() for i in range(256)),
                    "missing emergency allocation")
            reminder = reminder_proof(fields["nonce"])
        cuts.event("boundary", **fields)
        guard = {"blocks": faults.full, "inodes": faults.inodes, "changed": nullcontext, "space": limited_space,
                 "unreadable": lambda: faults.damaged("republished", target["sequence"])}[fault]
        with guard() as verify:
            if exhaust:
                fs = os.statvfs(guest.RECORDS)
                require((fs.f_ffree == 0 and fs.f_bavail > 0) if fault == "inodes"
                        else (fs.f_bavail == 0 and fs.f_ffree > 0), "ambiguous exhaustion")
                require(not cuts.changes(fd), "copy advanced before exhaustion")
            proc.send_signal(signal.SIGCONT)
            status = proc.wait(timeout=1800)
            if verify:
                verify()
            if exhaust:
                if not receipt_written(pin, prior):
                    cuts.event("held", **fields, status=status, enospc=fault,
                               receipt_under_pressure=False, product=cuts.product())
                    return
                extra = dict(enospc=fault, receipt_under_pressure=True)
        require(status > 0, "rollback unexpectedly completed")
        observed = observe(person, schedule=exhaust)
        require(before == (snapshot(OLD), snapshot(LIVE)), "held files changed")
        if exhaust:
            require(reminder == reminder_proof(fields["nonce"]), "reminder changed")
            extra.update(evidence(fields["nonce"], before, reminder))
        cuts.event("held", **fields, status=status, **observed, **extra)
