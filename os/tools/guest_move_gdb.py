"""GDB Python entry, launched on a fresh disposable ARM64 clone. Never attach."""
import json
import os
from pathlib import Path
import re
import subprocess
import time

import guest_cuts as cuts
import guest_move_catalog as catalog
import guest_migration as entry
from guest_migration import require
from guest_move_ops import Observer, rows, shape

# Linux AArch64. Numeric catchpoints also work with older syscall XML.
CALLS = {36: "symlinkat", 38: "renameat", 82: "fsync", 276: "renameat2"}
PROOF = entry.ROOT / "people"
FIX = entry.ROOT / "guest-people"


def snapshot(side):
    key = (PROOF / "proof.key").read_bytes()
    require(len(key) == 32, "missing guest key")
    result = subprocess.run([FIX, side], input=key, capture_output=True, check=True, timeout=30)
    return json.loads(result.stdout)


def fixture(back):
    stage = "written" if back else "before"
    require(snapshot("pai" if back else "lampos") == entry.read(PROOF / (stage + ".json")),
            "fixture changed")
    if back:
        for name in ("before", "live", "forgot"):
            entry.read(PROOF / (name + ".json"))


def request():
    case, nonce, pin = entry.MARKER.with_name("pai-cut-case").read_text().split()
    require(re.fullmatch("[0-9a-f]{32}", nonce) and re.fullmatch("[0-9a-f]{64}", pin),
            "invalid marker")
    baseline, direction, step = case.split("-", 2)
    require(int(baseline) in cuts.BASELINES and direction in ("forward", "back")
            and re.fullmatch(r"[a-z0-9-]+-(before|after)", step), "invalid operation")
    manifest, host = entry.inputs(pin)
    require(host == "lamp-f3a7" and os.listdir("/sys/class/net") == ["lo"], "wrong guest")
    back = direction == "back"
    state = entry.read(entry.RECORDS / cuts.STATE)
    args = ["--release-sha256", pin]
    if back:
        prior = entry.committed(manifest, pin)
        command = ["migrate-back", *args]
    else:
        prior = state["installed"]
        require(all(not os.path.lexists(entry.RECORDS / name)
                    for name in cuts.FILES - {cuts.STATE}), "not fresh")
        args = ["--channel-url", entry.CHANNEL, *args]
        subprocess.run([entry.UPDATER, "migration-check", *args], check=True,
                       capture_output=True, timeout=120)
        require(entry.read(entry.RECORDS / cuts.STATE) == state, "admission changed state")
        command = ["migrate", *args]
    require(prior["sequence"] == int(baseline), "wrong baseline")
    entry.check_scope(manifest, host, pin)
    fixture(back)
    target = {key: manifest[key] for key in ("sequence", "commit")}
    observer = Observer(direction, direction + "-" + step, (pin, prior, target))
    fields = dict(case=case, nonce=nonce, envelope_sha256=pin, sequence=target["sequence"])
    fields["boot"] = Path("/proc/sys/kernel/random/boot_id").read_text().strip().replace("-", "")
    if not back and int(baseline) == 21233:
        fields["both_agents"] = cuts.customer_agents(Path("/"))
    if back and int(baseline) == 21233:
        require((PROOF / "both-agents").read_text().strip() == pin, "missing seed agent proof")
        fields["both_agents"] = True
    return command, observer, fields


def decode(call, reg, string, directory):
    if call == "fsync":
        return (directory(reg(0)),), (reg(0),)
    if call == "symlinkat":
        name = Path(string(2))
        return (string(0), name if name.is_absolute() else directory(reg(1)) / name), (reg(1),)
    def full(i):
        name = Path(string(i + 1))
        return name if name.is_absolute() else directory(reg(i)) / name
    return (full(0), full(2)), (reg(0), reg(2))


def run():
    import gdb
    require(not gdb.selected_inferior().pid, "guest launch only")
    command, observer, fields = request()
    gdb.execute("set startup-with-shell off")
    gdb.execute("set pagination off")
    gdb.execute("set disable-randomization off")
    gdb.execute("file " + str(entry.UPDATER))
    gdb.execute("catch syscall " + " ".join(map(str, CALLS)))
    resume = "run " + " ".join(command)
    pending = None
    deadline = time.monotonic() + 1800
    while time.monotonic() < deadline:
        output = gdb.execute(resume, to_string=True)
        resume = "continue"
        inferior = gdb.selected_inferior()
        require(inferior.pid and "catchpoint" in output.lower(), "missed syscall")
        thread = gdb.selected_thread().ptid
        def reg(i):
            return int(gdb.parse_and_eval(f"$x{i}"))
        def string(i):
            return gdb.Value(reg(i)).cast(gdb.lookup_type("char").pointer()).string()
        def directory(fd):
            slot = "cwd" if fd & 0xffffffff == 0xffffff9c else f"fd/{fd}"
            return Path(os.readlink(f"/proc/{inferior.pid}/{slot}"))
        call = CALLS[reg(8)]
        if "call to syscall" in output:
            require(pending is None, "overlapping syscall")
            pending = thread, call
            if call in ("fsync", "symlinkat") and not observer.queue:
                continue
            paths, fds = decode(call, reg, string, directory)
            if call == "renameat2" and observer.queue:
                require(reg(4) == 1, "rename without NOREPLACE")
            hit = observer.begin(call, paths, fds)
        else:
            require("returned from syscall" in output and pending == (thread, call),
                    "unexpected return")
            pending = None
            hit = observer.end(reg(0))
        if hit:
            proof = catalog.expected_proof((PROOF / "proof.key").read_bytes(), observer.plan)
            cuts.event("boundary", syscall=call, shape=observer.shape, stores=proof,
                       edge="before" if pending else "after", **fields)
            time.sleep(90)
            raise ValueError("host power cut missed")
    raise ValueError("operation missed")


def plan():
    require(entry.synthetic() == "lamp-f3a7", "wrong guest")
    pin = entry.digest(entry.BUILD / entry.ENV)
    manifest, _ = entry.inputs(pin)
    if not (entry.RECORDS / cuts.KEPT).exists():
        prior = entry.read(entry.RECORDS / cuts.STATE)["installed"]
        require(prior["sequence"] == 21233 and cuts.customer_agents(Path("/")), "wrong seed")
        with (PROOF / "both-agents").open("x") as out:
            out.write(pin)
        return
    entry.committed(manifest, pin)
    data = entry.read(entry.RECORDS / cuts.DATA)
    require(data["version"] == 2 and data["phase"] == "Committed", "need move calibration")
    baseline = entry.read(entry.RECORDS / cuts.STATE)["previous"]["sequence"]
    require(baseline in cuts.BASELINES, "unexpected predecessor")
    if baseline == 21233:
        require((PROOF / "both-agents").read_text().strip() == entry.digest(entry.BUILD / entry.ENV),
                "missing agent evidence")
    catalog.validate(Path("/"), data)
    parents = catalog.missing(Path("/"), data["items"])
    cases = [f"{baseline}-{row}" for direction in ("forward", "back")
             for row in rows(direction, data, parents)]
    print(json.dumps(dict(rows=cases, shape=shape(data), envelope_sha256=pin,
                          sequence=manifest["sequence"])))


if __name__ == "__main__":
    plan()
