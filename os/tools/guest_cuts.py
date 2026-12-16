"""Journal cut controller for an isolated synthetic ARM64 guest only."""
import argparse
import contextlib
import ctypes
import json
import os
from pathlib import Path
import re
import select
import signal
import struct
import subprocess
import sys
import time

import guest_migration as entry
from guest_migration import require

BASELINES = (21233, 21434)
FAULTS = ("power", "full", "damaged", "start")
ACTIVE = "migration-active.json"
DATA = "rename-data.json"
STATE = "state.json"
KEPT = "migration-kept.json"
UNDONE = "migration-reversed.json"
FILES = {ACTIVE, DATA, STATE, KEPT, UNDONE}
FORWARD = ("programs", "graph", "copying", "publishing", "verified", "pinned",
           "accounts", "settings", "switch", "new-state", "committed", "kept")
COPY_BACK = ("copyback", "replacing", "pruning")
RESTORE = ("restoring", "withdrawing", "old-state", "reversed", "retired", "outcome")
# For an interrupted forward job, abandon the owned child at the prefix end
# and watch the installed migrate-back command. Never manufacture a receipt.
ROUTES = {
    "forward": ((), FORWARD),
    "early": (FORWARD[:2], ("outcome",)),
    "copy": (FORWARD[:4], ("reversing", "reversed", "retired", "outcome")),
    "abort": (FORWARD[:9], ("old-state", "reversing", "reversed", "retired", "outcome")),
    "incomplete": (FORWARD[:10], ("old-state",)),
    "committed": (FORWARD[:11], RESTORE),
    "back": (FORWARD, ("republished",) + COPY_BACK + RESTORE),
}


EXHAUSTION = ("blocks", "inodes")


def cases(unsupported=False):
    # Preserve publication order within each route and keep the first
    # customer cohort contiguous for the host launcher.
    for baseline in BASELINES:
        for fault in FAULTS:
            for route, (_, steps) in ROUTES.items():
                for step in steps:
                    if route == "incomplete" and fault != "full":
                        continue
                    terminal = step in ("kept", "outcome") and fault != "power"
                    if terminal != unsupported:
                        continue
                    name = f"{baseline}-{route}-{step}-{fault}"
                    yield name, (baseline, route, step, fault)
            if not unsupported and fault == "power":
                yield f"{baseline}-cleanup-kept-power", (baseline, "cleanup", "kept", "power")
        if not unsupported:
            for fault in ("unreadable", "changed", "space", "idle", *EXHAUSTION):
                step = "copyback" if fault in ("changed", *EXHAUSTION) else "republished"
                yield f"{baseline}-held-{step}-{fault}", (baseline, "held", step, fault)


def classify(name, obj, pin, prior, target, back):
    if name in (ACTIVE, KEPT, UNDONE):
        require(entry.sha(obj["release"].encode()) == pin and obj["old"]["installed"] == prior,
                "foreign job")
        phase = obj["phase"]
        require(phase in ("Programs", "Graph", "Settings", "Switch"), "unknown job")
        if name == UNDONE:
            return "outcome"
        if name == KEPT or back:
            require(phase == "Switch", "unexpected handoff")
            return "kept" if name == KEPT else "republished"
        return phase.lower()
    if name == STATE:
        if obj["installed"] == prior:
            return "old-state"
        require(obj["installed"] == target and obj["previous"] == prior, "foreign state")
        return "new-state"
    require(name == DATA and obj["sequence"] == target["sequence"] and obj["version"] == 1,
            "foreign transaction")
    require(obj["phase"] in ("Verified", "Copying", "Publishing", "Committed", "Reversing",
                             "CopyBack", "Replacing", "Pruning", "Restoring", "Withdrawing", "Reversed"), "unknown data phase")
    if obj["phase"] == "Reversed":
        require(isinstance(obj["items"], list), "bad reversal")
        if obj["items"]:
            return "reversed"
        require(obj["secret"] == [0] * 32 and obj.get("accounts") is None
                and obj["people"] == dict(scopes={}, days=None, mirror=None, faces=None),
                "partial retirement")
        return "retired"
    if obj["phase"] != "Verified":
        return obj["phase"].lower()
    graph, accounts = obj["graph"], obj.get("accounts")
    for field in (graph, accounts):
        require(field is None or re.fullmatch("[0-9a-f]{64}", field), "bad seal")
    if graph is None:
        require(accounts is None, "account seal before graph")
        return "verified"
    return "pinned" if accounts is None else "accounts"


def moved(buf):
    # inotify_event, including padding at the end of the filename.
    result = []
    while buf:
        wd, mask, _, size = struct.unpack_from("=iIII", buf)
        require(wd > 0 and mask in (0x80, 0x40000080) and 0 < size <= len(buf) - 16, "lost journal event")
        name = os.fsdecode(buf[16:16 + size].split(b"\0", 1)[0])
        if name in FILES:
            result.append(name)
        buf = buf[16 + size:]
    return result


@contextlib.contextmanager
def notifications():
    libc = ctypes.CDLL(None, use_errno=True)
    fd = libc.inotify_init1(os.O_CLOEXEC | os.O_NONBLOCK)
    require(fd >= 0, "no inotify")
    try:
        require(libc.inotify_add_watch(fd, os.fsencode(entry.RECORDS), 0x80) > 0,
                "cannot watch records")
        yield fd
    finally:
        os.close(fd)


def changes(fd):
    found = []
    while True:
        try:
            buf = os.read(fd, 65536)
        except BlockingIOError:
            return found
        require(buf, "lost watcher")
        found.extend(moved(buf))


def stop_at(proc, fd, steps, identity, back):
    deadline = time.monotonic() + 1800
    remaining = list(steps)
    while remaining:
        expected = remaining.pop(0)
        names = []
        while not names:
            require(proc.poll() is None and time.monotonic() < deadline, "boundary missed")
            if select.select([fd], [], [], 0.25)[0]:
                names = changes(fd)
        proc.send_signal(signal.SIGSTOP)
        _, status = os.waitpid(proc.pid, os.WUNTRACED)
        if not os.WIFSTOPPED(status):
            proc.returncode = os.waitstatus_to_exitcode(status)
            raise ValueError("child already exited")
        names.extend(changes(fd))
        require(len(names) == 1, "coalesced journal boundaries")
        # The atomic rename event precedes the directory sync. Complete that
        # sync with the writer stopped and reject a subsequent publication.
        directory = os.open(entry.RECORDS, os.O_DIRECTORY | os.O_RDONLY)
        try:
            os.fsync(directory)
        finally:
            os.close(directory)
        name = names[0]
        actual = classify(name, entry.read(entry.RECORDS / name), *identity, back)
        # An untouched pair takes the direct path. Never credit an
        # unobserved copy-back boundary when that was the requested cut.
        if expected == "copyback" and actual == "restoring" and "restoring" in remaining:
            expected = "restoring"
            remaining = remaining[remaining.index(expected) + 1:]
        require(actual == expected and not changes(fd), "wrong journal boundary")
        if remaining:
            proc.send_signal(signal.SIGCONT)


@contextlib.contextmanager
def child(command):
    with notifications() as fd, subprocess.Popen(command, stdout=subprocess.DEVNULL,
                                                 stderr=subprocess.DEVNULL) as proc:
        try:
            yield proc, fd
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=10)


def event(kind, **fields):
    print("PAI-CUT " + json.dumps(dict(event=kind, **fields), sort_keys=True), flush=True)


def product():
    # Query both units in one invocation. is-active --quiet succeeds if
    # either unit is active and would also accept two running products.
    result = subprocess.run(["systemctl", "is-active", "lampos.target", "pai.target"],
                            capture_output=True, text=True, timeout=15)
    states = result.stdout.splitlines()
    require(result.returncode in (0, 3, 4) and len(states) == 2
            and all(state in ("active", "inactive", "failed", "unknown", "activating",
                              "deactivating", "reloading", "maintenance") for state in states),
            "missing target evidence")
    return dict(legacy=states[0], candidate=states[1],
                pending=os.path.lexists(entry.RECORDS / ACTIVE))


def customer_agents(root):
    for name in ("hermes", "openclaw"):
        wrapper = root / "usr/local/bin" / name
        unit = root / "etc/systemd/system" / f"lamp-{name}-gateway.service"
        require(wrapper.is_file() and not wrapper.is_symlink() and os.access(wrapper, os.X_OK)
                and unit.is_file() and not unit.is_symlink(), "missing stock agent")
    return True


def attempt(case, pin, nonce):
    from guest_faults import inject
    baseline, route, step, fault = dict(cases())[case]
    require(isinstance(pin, str) and re.fullmatch("[0-9a-f]{64}", pin), "invalid pin")
    manifest, host = entry.inputs(pin)
    require(host == "lamp-f3a7" and re.fullmatch("[0-9a-f]{32}", nonce), "wrong guest")
    marker = entry.MARKER.with_name("pai-cut-case")
    require(marker.read_text().strip() == f"{case} {nonce} {pin}", "not a cut clone")
    prior = entry.read(entry.RECORDS / STATE)["installed"]
    require(prior["sequence"] == baseline and all(
        not os.path.lexists(entry.RECORDS / name) for name in FILES - {STATE}), "not fresh")
    target = {k: manifest[k] for k in ("sequence", "commit")}
    identity = pin, prior, target
    args = ["--channel-url", entry.CHANNEL, "--release-sha256", pin]
    before = entry.digest(entry.RECORDS / STATE)
    subprocess.run([str(entry.UPDATER), "migration-check", *args], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120)
    require(entry.digest(entry.RECORDS / STATE) == before, "admission changed state")
    entry.check_scope(manifest, host, pin)
    command = [str(entry.UPDATER), "migrate", *args]
    fields = dict(case=case, nonce=nonce, envelope_sha256=pin, sequence=target["sequence"])
    if baseline == 21233 and fault == "power":
        fields["both_agents"] = customer_agents(Path("/"))
    if route == "held":
        import guest_held
        return guest_held.attempt(command, identity, manifest, fields, fault)
    prefix, sequence = ROUTES["forward" if route == "cleanup" else route]
    if prefix:
        if route == "back":
            subprocess.run(command, check=True, timeout=1800, stdout=subprocess.DEVNULL,
                           stderr=subprocess.DEVNULL)
            require(entry.committed(manifest, pin) == prior, "wrong predecessor")
        else:
            with child(command) as (proc, fd):
                stop_at(proc, fd, prefix, identity, False)
        command = [str(entry.UPDATER), "migrate-back", "--release-sha256", pin]
    with child(command) as (proc, fd):
        stop_at(proc, fd, sequence[:sequence.index(step) + 1], identity, bool(prefix))
        if route == "cleanup":
            import guest_held
            require(entry.committed(manifest, pin) == prior, "wrong kept decision")
            fields.update(guest_held.before_cleanup(pin, nonce, fd))
        event("boundary", **fields)
        if fault == "power":
            # The host must cut VM power, never substitute a process kill.
            time.sleep(90)
            raise ValueError("power cut not observed")
        with inject(fault, route, step, target["sequence"]) as verify:
            proc.send_signal(signal.SIGCONT)
            status = proc.wait(timeout=1800)
            verify()
            event("injected", status=status, product=product(), **fields)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=["plan", "unsupported", *dict(cases())])
    parser.add_argument("--pin")
    parser.add_argument("--nonce")
    args = parser.parse_args()
    if args.case in ("plan", "unsupported"):
        print(json.dumps(list(dict(cases(unsupported=args.case == "unsupported")))))
        return 0
    try:
        attempt(args.case, args.pin, args.nonce)
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError, struct.error):
        event("uncovered", case=args.case)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
