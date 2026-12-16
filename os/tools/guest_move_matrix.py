"""Power-cut and recovery receipts for a calibrated guest_move_ops plan."""
import argparse
import json
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import time

import guest_cuts as cuts
import guest_inventory as inventory
import guest_matrix as matrix
import guest_migration as entry
import guest_move_catalog as catalog
import guest_move_gdb as probe
from guest_migration import require
from guest_move_ops import DECISIONS

CALL = {"slot-sync": "fsync", "rename": "renameat2", "destination-sync": "fsync", "source-sync": "fsync",
        "create": "symlinkat", "stage-sync": "fsync", "replace": "renameat", "sync": "fsync"}


def parse(case):
    baseline, direction, tail = case.split("-", 2)
    step, edge = tail.rsplit("-", 1)
    require(baseline in map(str, cuts.BASELINES) and direction in DECISIONS
            and edge in ("before", "after"), "unknown guest row")
    if step in DECISIONS[direction] or (direction == "back" and step == "parents-pinned"):
        return int(baseline), direction, edge, ("renameat", "renameat2")
    match = re.fullmatch(r"(store|parent|link)-(0|[1-9][0-9]*)-([a-z-]+)", step)
    require(match and (match[1] != "parent" or direction == "back")
            and (match[3] != "slot-sync" or match[1] == "parent")
            and match[3] in CALL and (match[1] != "link") ==
            (match[3] in ("rename", "destination-sync", "source-sync", "slot-sync")), "unknown operation")
    return int(baseline), direction, edge, (CALL[match[3]],)


def boot():
    return Path("/proc/sys/kernel/random/boot_id").read_text().strip().replace("-", "")


PRODUCT_SLICES = ("pai.slice", "pai-parts.slice", "pai-voice.slice", "pai-apps.slice")


def active_slices():
    # Listing existing units avoids asking systemd to load a missing unit.
    result = subprocess.run(["systemctl", "list-units", "--type=slice", "--state=active",
                             "--plain", "--full", "--no-legend", "--no-pager"],
                            capture_output=True, text=True, check=True, timeout=15)
    units = set()
    for line in result.stdout.splitlines():
        if not line.strip():
            continue
        columns = line.split()
        require(len(columns) >= 4 and columns[0].endswith(".slice") and columns[2] == "active",
                "unreadable slice state")
        units.add(columns[0])
    require("-.slice" in units, "incomplete slice listing")
    return sorted(units.intersection(PRODUCT_SLICES))


def sample_slices():
    try:
        return active_slices()
    except (OSError, ValueError, subprocess.SubprocessError):
        return None  # Diagnostics must not suppress the independent recovery evidence.


def slice_members(group):
    """Include nested service cgroups. An absent slice differs from an empty one."""
    if not group.exists():
        return None
    require(group.is_dir() and not group.is_symlink(), "invalid slice cgroup")
    pids = {int(pid) for pid in (group / "cgroup.procs").read_text().split()}
    require(all(pid > 0 for pid in pids), "unreadable member")
    for child in group.iterdir():
        if child.is_dir():
            members = slice_members(child)
            require(members is not None, "cgroup changed during read")
            pids.update(members)
    events = dict(row.split() for row in (group / "cgroup.events").read_text().splitlines())
    require(events["populated"] == str(int(bool(pids))), "cgroup population changed")
    return sorted(pids)


def slice_snapshot(root):
    require((root / "cgroup.controllers").is_file(), "requires unified cgroups")
    active = active_slices()
    tree = root / "pai.slice"
    result = {}
    for name in PRODUCT_SLICES:
        members = slice_members(tree if name == "pai.slice" else tree / name)
        result[name] = dict(active=name in active, members=members)
    return result


def settled_slices():
    require(entry.synthetic() == "lamp-f3a7", "wrong guest")
    samples = []
    for index in range(2):
        if index:
            time.sleep(2)
        jobs = subprocess.run(["systemctl", "list-jobs", "--no-legend", "--no-pager"],
                              capture_output=True, text=True, check=True, timeout=15)
        require(not jobs.stdout.strip(), "systemd jobs still pending")
        samples.append(slice_snapshot(Path("/sys/fs/cgroup")))
    require(samples[0] == samples[1], "slice membership changing")
    state = entry.read(entry.RECORDS / cuts.STATE)["installed"]
    require(state["sequence"] in cuts.BASELINES, "expected original installation")
    return dict(boot=boot(), baseline=state["sequence"], slices=samples[0])


def compare_slices(before, after):
    require(before["baseline"] == after["baseline"] in cuts.BASELINES
            and before["boot"] == after["boot"] and re.fullmatch("[a-f0-9]{32}", before["boot"]),
            "different boot or baseline")
    return {name: dict(before=before["slices"][name], after=after["slices"][name])
            for name in PRODUCT_SLICES if before["slices"][name] != after["slices"][name]}


def verify_people(back):
    returned = probe.snapshot("lampos")
    before = entry.read(probe.PROOF / "before.json")
    if not back:
        require(before == returned, "forward rollback changed people")
        return
    stages = [before] + [entry.read(probe.PROOF / (name + ".json"))
                         for name in ("live", "forgot", "written")] + [returned]
    data = b"\n".join(json.dumps(stage).encode() for stage in stages)
    result = subprocess.run([probe.FIX, "verify"], input=data, capture_output=True,
                            timeout=30, check=True)
    require(result.stdout.strip() == b"PASS memories 0/2 faces 0/1", "wrong fixture result")


def recover():
    case, nonce, pin = entry.MARKER.with_name("pai-cut-case").read_text().split()
    baseline, direction, _, _ = parse(case)
    require(entry.synthetic() == "lamp-f3a7", "wrong guest")
    result = matrix.recovered(pin, baseline, "operation")
    require(result["ok"] and result["product"]["pending"] is False, "pending recovery")
    matrix.check_product(result["product"], "legacy")
    first = sample_slices()
    verify_people(direction == "back")
    proof = catalog.returned_proof((probe.PROOF / "proof.key").read_bytes(), Path("/"))
    cuts.event("recover", stores=proof, case=case, nonce=nonce, envelope_sha256=pin, baseline=baseline,
               boot=boot(), people=True, slices=[first, sample_slices()], **result)


def seed(folder, stage, fields):
    case, pin, nonce = (fields[k] for k in ("case", "envelope_sha256", "nonce"))
    parse(case)
    require(stage in ("cut", "recover") and re.fullmatch("[a-f0-9]{64}", pin)
            and re.fullmatch("[a-f0-9]{32}", nonce), "invalid seed")
    folder.mkdir(mode=0o700)
    for module in (*matrix.MODULES, "guest_move_catalog", "guest_move_ops", "guest_move_gdb", "guest_move_matrix"):
        shutil.copyfile(Path(__file__).with_name(module + ".py"), folder / (module + ".py"))
    cmd = "exec python3 -B /media/seed/guest_move_matrix.py recover"
    if stage == "cut":
        cmd = ("exec env LC_ALL=C PYTHONDONTWRITEBYTECODE=1 gdb -nx -nh -batch "
               "-iex 'set auto-load off' -ex 'python import sys; sys.path.insert(0, "
               "\"/media/seed\"); import guest_move_gdb; guest_move_gdb.run()'")
    script = folder / "check.sh"
    script.write_text(f"""#!/bin/sh
set -euC
test "$(uname -m)" = aarch64
test "$(hostname)" = lamp-f3a7
systemd-detect-virt --vm --quiet
umask 077
printf '%s\\n' 'synthetic stores only' > /run/pai-guest-rollback
printf '%s\\n' '{case} {nonce} {pin}' > /run/pai-cut-case
{cmd}
""")
    script.chmod(0o700)


def check(case, evidence, seen):
    baseline, _, edge, calls = parse(case)
    (boundary, first), (recovery, last) = evidence
    for stage, host in (("cut", first), ("recover", last)):
        require(host["stage"] == stage and host["offline"] is True, "missing offline evidence")
    disk = first["disk"]
    require(first["fresh"] is True and first["power_cut"] is True and last["disk"] == disk
            and re.fullmatch("[0-9a-f]{64}", disk) and disk not in seen, "wrong clone")
    require(boundary["syscall"] in calls and boundary["edge"] == edge
            and type(boundary["sequence"]) is int and boundary["sequence"] > 21525
            and (baseline != 21233 or boundary.get("both_agents") is True), "bad operation")
    require(all(re.fullmatch("[0-9a-f]{32}", row["boot"]) for row in (boundary, recovery))
            and boundary["boot"] != recovery["boot"], "reboot missing")
    require(re.fullmatch("[0-9a-f]{64}", boundary["stores"])
            and recovery["stores"] == boundary["stores"], "changed roots or Hermes links")
    require(recovery["baseline"] == baseline and recovery["ok"] is True
            and recovery["people"] is True and recovery["product"]["pending"] is False,
            "recovery incomplete")
    matrix.check_product(recovery["product"], "legacy")
    samples = recovery.get("slices")
    require(isinstance(samples, list) and len(samples) == 2
            and all(row is None or (isinstance(row, list) and all(name in PRODUCT_SLICES for name in row)
                                    and row == sorted(set(row))) for row in samples), "missing slice evidence")
    seen.add(disk)


def run(calibration, pin, driver, folder, only=None):
    plan = calibration["rows"]
    require(calibration["envelope_sha256"] == pin
            and re.fullmatch("[0-9a-f]{64}", calibration["shape"]), "wrong calibration")
    require(isinstance(plan, list) and plan and len(plan) == len(set(plan)), "invalid plan")
    for case in plan:
        parse(case)
    if only is not None:
        require(only in plan, "uncalibrated case")
        plan = [only]
    folder.mkdir(mode=0o700)
    inventory.save(folder / "requested.json", dict(calibration, rows=plan))
    seen = set()
    for case in plan:
        fields = dict(case=case, nonce=secrets.token_hex(16), envelope_sha256=pin)
        work = folder / case
        work.mkdir(mode=0o700)
        evidence = []
        for stage in ("cut", "recover"):
            iso = work / stage
            seed(iso, stage, fields)
            out = subprocess.run([driver, stage, case, pin, fields["nonce"], iso.resolve()],
                                 check=True, capture_output=True, timeout=4200)
            names = ["boundary" if stage == "cut" else stage, "host"]
            records = matrix.events(out.stdout, fields, names)
            inventory.save(work / (stage + ".json"), records)
            if stage == "cut":
                require(records[0]["shape"] == calibration["shape"]
                        and records[0]["sequence"] == calibration["sequence"],
                        "wrong move layout or release")
            evidence.append(records)
        check(case, evidence, seen)
        first, last = evidence[1][0]["slices"]
        print(case, "observed and recovered", "active candidate slices before/after proof",
              first, last, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="mode", required=True)
    commands.add_parser("recover")
    commands.add_parser("slices")
    compare = commands.add_parser("compare-slices")
    compare.add_argument("before", type=Path)
    compare.add_argument("after", type=Path)
    host = commands.add_parser("run")
    for arg in ("plan", "pin", "driver", "folder"):
        host.add_argument(arg)
    host.add_argument("--only")
    args = parser.parse_args()
    if args.mode == "slices":
        print(json.dumps(settled_slices(), sort_keys=True))
    elif args.mode == "compare-slices":
        print(json.dumps(compare_slices(entry.read(args.before), entry.read(args.after)), sort_keys=True))
    elif args.mode == "recover":
        recover()
    else:
        run(entry.read(Path(args.plan)), args.pin, args.driver, Path(args.folder), args.only)
