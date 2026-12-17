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

# The first switch can spend the updater's entire default quiet-wait-s
# between Programs and Graph. Recovery never waits for a quiet moment.
JOB_SECONDS = 1800
QUIET_SECONDS = 3600
SWITCH_SECONDS = JOB_SECONDS + QUIET_SECONDS

BASELINES = (21233, 21434)
FAULTS = ("power", "full", "inodes", "damaged", "start")
ACTIVE = "migration-active.json"
DATA = "rename-data.json"
STATE = "state.json"
KEPT = "migration-kept.json"
UNDONE = "migration-reversed.json"
HELD = "migration-held.json"
FILES = {ACTIVE, DATA, STATE, KEPT, UNDONE}
FORWARD = ("programs", "parking", "stopping", "moving", "verified", "pinned",
           "graph", "accounts", "settings",
           "switch-owned", "committed", "switch-released", "new-state", "kept")
RESTORE = ("restoring", "withdrawing", "old-state", "reversed", "retired", "outcome")


def through(step):
    return FORWARD[:FORWARD.index(step) + 1]


# Prefixes end at the last durable write before abandoning the owned process.
ROUTES = {
    "forward": ((), FORWARD),
    "early": (through("stopping"), ("outcome",)),
    "move": (through("moving"), ("reversing", "reversed", "retired", "outcome")),
    "abort": (through("switch-owned"), ("old-state", "reversing", "reversed", "retired", "outcome")),
    "incomplete": (through("switch-owned"), ("old-state",)),
    "committed": (through("committed"), RESTORE),
    "back": (FORWARD, ("republished", "reacquired") + RESTORE),
}


EXHAUSTION = ("blocks", "inodes")


def cases(unsupported=False):
    # Preserve publication order within each route and keep the first
    # customer cohort contiguous for the host launcher.
    for baseline in BASELINES:
        for fault in FAULTS:
            for route, (_, steps) in ROUTES.items():
                for step in steps:
                    if route == "incomplete" and fault not in ("full", "inodes"):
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
                step = "restoring" if fault == "changed" else "reacquired"
                yield f"{baseline}-held-{step}-{fault}", (baseline, "held", step, fault)


def classify(name, obj, pin, prior, target, back):
    if name in (ACTIVE, KEPT, UNDONE):
        require(entry.sha(obj["release"].encode()) == pin and obj["old"]["installed"] == prior,
                "foreign job")
        phase = obj["phase"]
        require(phase in ("Programs", "Parking", "Stopping", "Graph", "Settings", "Switch"), "unknown job")
        if name == UNDONE:
            return "outcome"
        if phase == "Switch":
            owned = obj["skill_scratch_owned"]
            require(type(owned) is bool and not obj.get("isolating") and not obj.get("failure"),
                    "invalid skill ownership")
            if name == KEPT:
                require(not owned, "unreleased skills")
                return "kept"
            if back:
                return "reacquired" if owned else "republished"
            return "switch-owned" if owned else "switch-released"
        if name == KEPT or back:
            raise ValueError("unexpected handoff")
        return phase.lower()
    if name == STATE:
        if obj["installed"] == prior:
            return "old-state"
        require(obj["installed"] == target and obj["previous"] == prior, "foreign state")
        return "new-state"
    require(name == DATA and obj["sequence"] == target["sequence"] and obj["version"] == 2
            and isinstance(obj.get("moves"), dict) and obj.get("prior") is None,
            "foreign transaction")
    require(obj["phase"] in ("Verified", "Moving", "Committed", "Reversing",
                             "Restoring", "Withdrawing", "Reversed"), "unknown data phase")
    if obj["phase"] == "Reversed":
        require(isinstance(obj["items"], list), "bad reversal")
        if obj["items"]:
            return "reversed"
        require(entry.retired_moves(obj) and obj["secret"] == [0] * 32 and obj.get("accounts") is None
                and obj["people"] == dict(scopes={}, days=None, mirror=None, faces=None),
                "partial retirement")
        return "retired"
    if obj["phase"] == "Restoring" and obj.get("legacy_parents"):
        identities = list(obj["legacy_parents"].values())
        if all(key == [0, 0] for key in identities):
            return "restoring"
        require(all(isinstance(key, list) and len(key) == 2 and all(type(n) is int and n > 0 for n in key)
                    for key in identities), "partial parent inventory")
        return "parents-pinned"
    if obj["phase"] != "Verified":
        return obj["phase"].lower()
    graph, accounts = obj["graph"], obj.get("accounts")
    for field in (graph, accounts):
        require(field is None or re.fullmatch("[0-9a-f]{64}", field), "bad seal")
    if graph is None:
        require(accounts is None, "account seal before graph")
        return "verified"
    return "pinned" if accounts is None else "accounts"


def moved(buf, *, outcomes=False):
    # inotify_event, including padding at the end of the filename.
    result = []
    while buf:
        wd, mask, _, size = struct.unpack_from("=iIII", buf)
        masks = (0x80, 0x40000080, 0x200, 0x40000200) if outcomes else (0x80, 0x40000080)
        require(wd > 0 and mask in masks and 0 < size <= len(buf) - 16, "lost journal event")
        name = os.fsdecode(buf[16:16 + size].split(b"\0", 1)[0])
        if outcomes:
            if mask == 0x40000200 and name == ".migration-reserve":
                result.append("release")
            elif mask == 0x80 and name == UNDONE:
                result.append("reversed")
            elif mask == 0x80 and name == HELD:
                result.append("held")
        elif name in FILES:
            result.append(name)
        buf = buf[16 + size:]
    return result


@contextlib.contextmanager
def notifications(*, outcomes=False):
    libc = ctypes.CDLL(None, use_errno=True)
    fd = libc.inotify_init1(os.O_CLOEXEC | os.O_NONBLOCK)
    require(fd >= 0, "no inotify")
    try:
        mask = 0x80 | 0x200 if outcomes else 0x80  # IN_MOVED_TO, optionally IN_DELETE
        require(libc.inotify_add_watch(fd, os.fsencode(entry.RECORDS), mask) > 0,
                "cannot watch records")
        yield fd
    finally:
        os.close(fd)


def changes(fd, *, outcomes=False):
    found = []
    while True:
        try:
            buf = os.read(fd, 65536)
        except BlockingIOError:
            return found
        require(buf, "lost watcher")
        found.extend(moved(buf, outcomes=outcomes))


# Bench inventory, independent of the transaction it is auditing.
# Each seed carries these expectations even if the journal omits a row.
def catalog():
    pairs = {
        "opt/lampOS/apps": "opt/pai/apps",
        "etc/lampos/decisions.key": "etc/pai/decisions.key",
    }
    for old, new, names in [
        ("var/lib/lampos-", "var/lib/pai-",
         "actions locks memory eyes seen policy peek schedule tasks skills-state cloud services "
         "control bridge apps-state apps-staging output-caps body agents hermes hermes.old "
         "hermes.new hermes-gateway openclaw openclaw.old openclaw.next openclaw.interrupted "
         "openclaw.interrupted-id codex claude setup/done setup/first-update"),
        ("var/lib/lampOS/", "var/lib/pai/", "voice light consent skills skills-dev selftest"),
        ("etc/lampOS/", "etc/pai/",
         "body/lamp.env person voice policy/jev.key skills/store.env zone.env setup/backend.json "
         "setup/display-name setup/voice setup/character setup/energy setup/language setup/quiet-hours "
         "setup/reports.json setup/wifi-setup.json sysstat-on skills/store-key.pub robot.toml ROBOT.md"),
        ("etc/systemd/system/lamp-", "etc/systemd/system/pai-",
         "peek.service.d/monitor.conf cmedia-speaker.service.d/zz-factory-speaker.conf "
         "cmedia-speaker.service.d/zzz-loudness-boost.conf"),
    ]:
        pairs.update((old + name, new + name) for name in names.split())
    return pairs


def expected_inventory(root, absent):
    pairs = catalog()
    private = root / "var/lib/private"
    if os.path.lexists(private):
        require(not private.is_symlink() and private.is_dir(), "invalid private parent")
        for child in private.iterdir():
            if child.name.startswith(("lampapp-", "paiapp-")):
                suffix = child.name.split("-", 1)[1]
                require(re.fullmatch("[a-z][a-z0-9-]{0,23}", suffix)
                        and not child.is_symlink() and child.is_dir(), "invalid dynamic root")
                pairs["var/lib/private/lampapp-" + suffix] = "var/lib/private/paiapp-" + suffix
    public = root / "var/lib"
    if public.is_dir():
        for child in public.iterdir():
            if child.name.startswith(("lampapp-", "paiapp-")):
                suffix = child.name.split("-", 1)[1]
                require(re.fullmatch("[a-z][a-z0-9-]{0,23}", suffix) and child.is_symlink(),
                        "invalid public app alias")
                pairs["var/lib/private/lampapp-" + suffix] = "var/lib/private/paiapp-" + suffix
    # An app removed after commit can survive only as an absence.
    for old in absent:
        if re.fullmatch("var/lib/private/lampapp-[a-z][a-z0-9-]{0,23}", old):
            pairs[old] = old.replace("/lampapp-", "/paiapp-")
    live, missing = set(), set()
    for old, new in pairs.items():
        if os.path.lexists(root / old) or os.path.lexists(root / new):
            live.add((old, new))
        else:
            if old.startswith("var/lib/private/"):
                require(not any(os.path.lexists(public / Path(path).name) for path in (old, new)),
                        "deleted app has a public alias")
            missing.add(old)
    require(missing == set(absent) and len(missing) == len(absent), "wrong planned absences")
    return live


def check_locations(root, data, route):
    # The child is stopped at publication. Reject a late observation even
    # if it has not yet emitted another journal event.
    phase = data["phase"]
    items = data["items"]
    if phase == "Reversed" and items == []:
        require(entry.retired_moves(data) and data.get("secret") == [0]*32
                and data.get("accounts") is None
                and data.get("people") == dict(scopes={}, days=None, mirror=None, faces=None),
                "partial retirement")
        return
    absent = data.get("moves", {}).get("absent")
    require(isinstance(items, list) and items and isinstance(absent, list), "missing inventory")
    pairs = [(i["old"], i["new"]) for i in items]
    require(len(pairs) == len(set(pairs)) and set(pairs) == expected_inventory(root, absent),
            "incomplete or duplicate move inventory")
    if phase == "Reversing":
        # An interrupted Switch has already moved all stores. An interrupted
        # Moving publication must still precede the first rename.
        require(route in ("move", "abort"), "unexpected reversal")
        phase = "Verified" if route == "abort" else "Moving"
    forward = phase in ("Verified", "Committed", "Restoring", "Withdrawing")
    for item in data["items"]:
        old, new = item["old"], item["new"]
        for name in (old, new):
            require(name.startswith(("var/lib/", "etc/", "opt/")) and ".." not in name.split("/"),
                    "invalid root")
        source, other = (new, old) if forward else (old, new)
        require(os.path.lexists(root / source), "missing move source")
        info = (root / source).lstat()
        require([info.st_dev, info.st_ino] == item["original"]
                and not os.path.lexists(root / other), "ambiguous move")
        if other.startswith("var/lib/private/"):
            require(not os.path.lexists(root / "var/lib" / Path(other).name), "stale app alias")


def sync_records():
    directory = os.open(entry.RECORDS, os.O_DIRECTORY | os.O_RDONLY)
    try:
        os.fsync(directory)
    finally:
        os.close(directory)


def stop_at(proc, fd, steps, identity, back, route=None):
    remaining = list(steps)
    waits_for_quiet = not back and "parking" in remaining
    deadline = time.monotonic() + (SWITCH_SECONDS if waits_for_quiet else JOB_SECONDS)
    parents = set()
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
        sync_records()
        name = names[0]
        data = entry.read(entry.RECORDS / name)
        actual = classify(name, data, *identity, back)
        if name == DATA:
            check_locations(Path("/"), data, route)
        require(actual == expected and not changes(fd), "wrong journal boundary")
        if actual == "restoring" and data.get("legacy_parents") and remaining:
            parents = set(data["legacy_parents"])
            remaining.insert(0, "parents-pinned")
        if actual == "parents-pinned":
            require(set(data["legacy_parents"]) == parents, "different parent inventory")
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
    sample = dict(legacy=states[0], candidate=states[1],
                  pending=os.path.lexists(entry.RECORDS / ACTIVE))
    if states == ["active", "active"]:
        # The switched graph publishes lampos.target as a relative alias.
        # Keep both raw answers. A joint show can collapse the two names.
        ids = []
        for name in ("lampos.target", "pai.target"):
            shown = subprocess.run(["systemctl", "show", "--property=Id,ActiveState", "--", name],
                                   capture_output=True, text=True, timeout=15)
            fields = shown.stdout.splitlines()
            require(shown.returncode == 0 and len(fields) == 2
                    and fields.count("ActiveState=active") == 1,
                    "unsettled target identity")
            fields.remove("ActiveState=active")
            identity = fields[0]
            require(identity in ("Id=lampos.target", "Id=pai.target"), "unknown target identity")
            ids.append(identity[3:])
        sample["ids"] = ids
        link = Path("/etc/systemd/system/lampos.target")
        sample["alias"] = link.is_symlink() and os.readlink(link) == "pai.target"
    return sample


def pressure(fault, fs):
    # Record the stock volume headroom immediately after the ENOSPC probe,
    # before continuing the stopped updater. Reserved blocks are not inodes.
    require((fault == "full" and fs.f_bavail == 0 and fs.f_ffree > 0)
            or (fault == "inodes" and fs.f_ffree == 0 and fs.f_bavail > 0),
            "ambiguous disk exhaustion")
    return dict(enospc=fault, blocks=fs.f_bavail, inodes=fs.f_ffree)


def customer_agents(root):
    for name in ("hermes", "openclaw"):
        wrapper = root / "usr/local/bin" / name
        unit = root / "etc/systemd/system" / f"lamp-{name}-gateway.service"
        store = root / "var/lib" / f"lampos-{name}"
        require(wrapper.is_file() and not wrapper.is_symlink() and os.access(wrapper, os.X_OK)
                and store.is_dir() and not store.is_symlink(), "missing stock agent")
        # Stock 21233 has both agents but installs the Hermes gateway only
        # when enabled. Never treat a dangling override as an absent unit.
        if name == "openclaw" or os.path.lexists(unit):
            require(unit.is_file() and not unit.is_symlink(), "invalid stock gateway")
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
            subprocess.run(command, check=True, timeout=SWITCH_SECONDS, stdout=subprocess.DEVNULL,
                           stderr=subprocess.DEVNULL)
            require(entry.committed(manifest, pin) == prior, "wrong predecessor")
        else:
            with child(command) as (proc, fd):
                stop_at(proc, fd, prefix, identity, False)
        command = [str(entry.UPDATER), "migrate-back", "--release-sha256", pin]
    with child(command) as (proc, fd):
        stop_at(proc, fd, sequence[:sequence.index(step) + 1], identity, bool(prefix), route)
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
            if fault in ("full", "inodes"):
                fields["pressure"] = pressure(fault, os.statvfs(entry.RECORDS))
                require(not changes(fd), "job advanced before exhaustion")
            # An explicit undo can finish after reclaiming the reserve.
            # Observe deletion and terminal rename on one ordered queue.
            # Keep this separate from the exact journal boundary watcher.
            watch = bool(prefix) and route != "incomplete" and fault in ("full", "inodes")
            with notifications(outcomes=True) if watch else contextlib.nullcontext() as outcome_fd:
                proc.send_signal(signal.SIGCONT)
                # A fault at Programs resumes before the conversation check.
                before_quiet = route == "forward" and step == "programs"
                status = proc.wait(timeout=SWITCH_SECONDS if before_quiet else JOB_SECONDS)
                if watch:
                    fields["outcome_order"] = changes(outcome_fd, outcomes=True)
            verify()
            if route == "incomplete":
                active = entry.read(entry.RECORDS / ACTIVE)
                require(entry.sha(active["release"].encode()) == pin and active["old"]["installed"] == prior
                        and active["phase"] == "Switch", "foreign pending job")
                require(classify(DATA, entry.read(entry.RECORDS / DATA), *identity, True) == "retired",
                        "reversal unfinished")
                fields["outcome_blocked"] = True
            sample = product()
        # Keep the pre-cleanup sample, but never signal the host while
        # temporary inode files can still survive a power cut.
        if fault in ("full", "inodes"):
            sync_records()
        event("injected", status=status, product=sample, **fields)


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
    except entry.UntrustedScheduleClock:
        event("uncovered", case=args.case, reason="schedule-clock-untrusted")
        return 2
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError, struct.error):
        event("uncovered", case=args.case)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
