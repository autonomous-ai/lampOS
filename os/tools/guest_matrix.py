"""Host coordinator and read-only check.sh seed for each isolated cut VM."""
import argparse
import contextlib
import io
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import sys
import tempfile
import time

import guest_cuts as cuts
import guest_inventory as inventory
import guest_migration as guest
import guest_retry
from guest_migration import require

STAGES = ("cut", "recover", "audit", "retry")
MODULES = ("guest_cuts", "guest_faults", "guest_held", "guest_inventory", "guest_matrix",
           "guest_migration", "guest_retry")


def key(case, pin, nonce):
    require(case in dict(cuts.cases()) and re.fullmatch("[0-9a-f]{64}", pin)
            and re.fullmatch("[0-9a-f]{32}", nonce), "invalid case")
    return dict(case=case, envelope_sha256=pin, nonce=nonce)


def check_product(sample, expected):
    other = "candidate" if expected == "legacy" else "legacy"
    alias = (expected == "candidate" and sample[other] == "active"
             and sample.get("ids") == ["pai.target", "pai.target"] and sample.get("alias") is True)
    require(sample[expected] == "active" and (alias or sample[other] in ("inactive", "failed", "unknown")),
            "expected exactly one active product target")


def start_labels(reason):
    # Match world::run_program's two start forms. Never use journal text
    # as command input or return a unit name, status string or stderr.
    match = re.match(r"systemctl start (--no-block -- )?([a-zA-Z0-9@_.-]+)"
                     r"( did not finish within [0-9]+ s|: exit status: [0-9]+: )", reason)
    if not match:
        return set()
    queued, unit, result = match.groups()
    component = {
        "lampos.target": "target", "lamp-voice.service": "voice",
        "lamp-expression.service": "expression", "lamp-body.service": "body",
        "lamp-bridge.service": "bridge", "lamp-control.service": "control",
        "lamp-health.service": "health", "lamp-setup.service": "setup",
        "lamp-memory.service": "memory", "lamp-schedule.service": "schedule",
        "lamp-openclaw-gateway.service": "gateway", "lamp-hermes-gateway.service": "gateway",
    }.get(unit)
    if not component:
        component = {"socket": "socket", "timer": "timer", "path": "path",
                     "service": "other-service"}.get(unit.rpartition(".")[2], "other")
    labels = {"start-" + component, "start-queued" if queued else "start-blocking"}
    if result.startswith(" did not finish"):
        return labels | {"start-timeout"}
    labels.add("start-exit")
    detail = reason[match.end():].lower()
    for needle, label in (("not found", "start-missing"), ("is masked", "start-masked"),
                          ("dependency", "start-dependency"), ("condition", "start-condition"),
                          ("timed out", "start-job-timeout"), ("failed", "start-job-failed")):
        if needle in detail:
            labels.add(label)
            break
    return labels


def recovery_labels():
    # systemd-run --collect may already have removed the unit. Multiple
    # attempts can share its name, so report observations, never a verdict.
    unit = "physical-migration-recovery.service"
    labels = set()
    try:
        log = subprocess.run(["journalctl", "--boot=0", "--no-pager", "--unit", unit,
                              "-n", "32", "-o", "json",
                              "--output-fields=_PID,UNIT,_SYSTEMD_UNIT,MESSAGE,UNIT_RESULT,EXIT_CODE"],
                             capture_output=True, timeout=5, check=True)
        for line in log.stdout.splitlines():
            row = json.loads(line)
            if not isinstance(row, dict):
                continue
            if row.get("_PID") == "1" and row.get("UNIT") == unit:
                if row.get("EXIT_CODE") == "exited":
                    labels.add("exited")
                if row.get("UNIT_RESULT") in ("exit-code", "timeout", "signal"):
                    labels.add("failed")
            msg = row.get("MESSAGE")
            if row.get("_SYSTEMD_UNIT") != unit or not isinstance(msg, str):
                continue
            labels.add("unit-output")
            _, marker, reason = msg.partition("legacy restart unconfirmed (")
            if not marker:
                continue
            labels.add("restart-unconfirmed")
            for prefix, category in (
                    ("systemctl start ", "start"),
                    ("required unit did not start:", "required"),
                    ("unsettled activation state", "unsettled"),
                    ("dormant unit unexpectedly started", "dormant"),
                    ("held service not confirmed stopped", "held-service"),
                    ("essential service not running:", "essential"),
                    ("no advancing legacy ring evidence", "ring"),
                    ("expected only the legacy target active", "targets")):
                if reason.startswith(prefix):
                    labels.add(category)
                    if category == "start":
                        labels.update(start_labels(reason))
                    break
    except (OSError, subprocess.SubprocessError, ValueError, RecursionError):
        return ["unavailable"]
    return sorted(labels) or ["no-evidence"]


def recovered(pin, prior, step):
    # A completed forward switch has no pending job. Exercise explicit undo
    # there only. Never manually fix an abandoned transaction.
    kept = None
    held = guest.RECORDS / cuts.HELD
    if os.path.lexists(held):
        return dict(ok=False, product=cuts.product(), kept=kept)
    if (guest.RECORDS / cuts.KEPT).exists():
        require(step == "kept", "unexpected commit")
        kept = cuts.product()
        check_product(kept, "candidate")
        with contextlib.redirect_stdout(io.StringIO()):
            guest.restore(pin)
    for _ in range(180):
        if not (guest.RECORDS / cuts.ACTIVE).exists() and (guest.RECORDS / cuts.UNDONE).exists():
            break
        time.sleep(1)
    else:
        return dict(ok=False, product=cuts.product(), kept=kept, recovery_labels=recovery_labels())
    if os.path.lexists(held):
        return dict(ok=False, product=cuts.product(), kept=kept)
    old = guest.outcome(cuts.UNDONE, pin)
    require(old["sequence"] == prior and guest.read(guest.RECORDS / cuts.STATE)["installed"] == old,
            "recovery missing")
    return dict(ok=True, product=cuts.product(), kept=kept)


def stages(case):
    _, route, _, fault = dict(cuts.cases())[case]
    if route == "cleanup":
        return ("cut", "recover")
    if route == "held":
        return ("cut", "recover") if fault in cuts.EXHAUSTION else ("cut",)
    return STAGES


def inside(stage, case, pin, nonce):
    fields = key(case, pin, nonce)
    require(stage in stages(case), "invalid stage")
    baseline, route, step, _ = dict(cuts.cases())[case]
    if stage == "audit":
        # This observer boots from a third disk. It sees both powered-down
        # guests read-only and keeps the private receipts off the serial line.
        with tempfile.TemporaryDirectory() as work:
            receipt = Path(work) / "before"
            before, after = Path("/mnt/before"), Path("/mnt/after")
            require(before.stat().st_dev != after.stat().st_dev, "same observer disk")
            first = inventory.run("capture", before, receipt)
            result = inventory.run("compare", after, receipt, Path(work) / "diff")
            require(first["baseline"] == result["baseline"] == baseline, "wrong audit baseline")
            cuts.event("audit", **fields, **result)
            return
    require(guest.synthetic() == "lamp-f3a7", "wrong guest")
    if stage == "cut":
        cuts.attempt(case, pin, nonce)
    elif route == "cleanup":
        import guest_held
        cuts.event("recover", **fields, **guest_held.after_cleanup(pin, nonce))
    elif route == "held":
        import guest_held
        guest_held.reboot(fields, baseline)
    elif stage == "recover":
        cuts.event("recover", **fields, baseline=baseline, **recovered(pin, baseline, step))
    else:
        result = guest_retry.retry(baseline, pin, case)
        cuts.event("retry", nonce=nonce, product=cuts.product(), **result)


def seed(folder, stage, case, pin, nonce):
    key(case, pin, nonce)
    require(stage in stages(case), "unknown stage")
    folder.mkdir(mode=0o700)
    for name in MODULES:
        shutil.copyfile(Path(__file__).with_name(name + ".py"), folder / (name + ".py"))
    script = folder / "check.sh"
    setup = "" if stage == "audit" else f"""
test "$(uname -m)" = aarch64
test "$(hostname)" = lamp-f3a7
test "$(cat /etc/hostname)" = lamp-f3a7
systemd-detect-virt --vm --quiet
umask 077
set -C
printf '%s\\n' 'synthetic stores only' > /run/pai-guest-rollback
printf '%s\\n' '{case} {nonce} {pin}' > /run/pai-cut-case
"""
    script.write_text(f"""#!/bin/sh
set -eu
{setup}
exec python3 -B /media/seed/guest_matrix.py inside {stage} {case} {pin} {nonce}
""")
    script.chmod(0o700)


def events(log, expected, names):
    rows = []
    for line in log.splitlines():
        if line.startswith(b"PAI-CUT "):
            record = json.loads(line[8:])
            require(all(record.get(k) == v for k, v in expected.items()), "foreign evidence")
            rows.append(record)
    require([r["event"] for r in rows] == names, "missing or unexpected events")
    return rows


def check_pressure(row, fault):
    evidence = row.get("pressure")
    require(isinstance(evidence, dict) and evidence.get("enospc") == fault
            and type(evidence.get("blocks")) is int and type(evidence.get("inodes")) is int,
            "missing disk evidence")
    blocks, inodes = evidence["blocks"], evidence["inodes"]
    require((fault == "full" and blocks == 0 and inodes > 0)
            or (fault == "inodes" and blocks > 0 and inodes == 0), "wrong disk pressure")


def check_reversal_trace(row):
    # Older observers supply no order. A reported hold can never be
    # reconciled with an ordinary reversal on this same fresh disk.
    order = row.get("outcome_order", [])
    require(order in ([], ["release"], ["reversed"], ["release", "reversed"],
                      ["reversed", "release"]), "held or inconsistent reversal trace")


def stage_timeout(stage, route):
    # Retain the original boot, injection and shutdown margin. A reversal
    # cut has three waits: the initial switch, the undo stop and its exit.
    budget = 4200
    if stage in ("cut", "retry"):
        budget += cuts.QUIET_SECONDS
    if stage == "cut" and route not in ("forward", "cleanup"):
        budget += cuts.JOB_SECONDS
    return budget


def run_row(case, pin, folder, driver, seen):
    baseline, route, step, fault = dict(cuts.cases())[case]
    nonce = secrets.token_hex(16)
    fields = key(case, pin, nonce)
    folder.mkdir(mode=0o700)
    disk = None
    sequence = None
    matched = False
    snapshot = None
    first_boot = None
    for stage in stages(case):
        iso = folder / stage
        seed(iso, stage, case, pin, nonce)
        # The Mac bench owns the hypervisor and ISO tools. Their adapter
        # must relay complete PAI-CUT lines, then a host-side attestation.
        output = subprocess.run([driver, stage, case, pin, nonce, iso.resolve()],
                                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                check=True, timeout=stage_timeout(stage, route)).stdout
        names = [stage]
        if stage == "cut":
            names = ["boundary"] if fault == "power" else ["boundary", "injected"]
        if route == "held" and stage == "cut":
            names = ["boundary", "held"]
        rows = events(output, fields, names + ["host"])
        host = rows.pop()
        require(host["stage"] == stage and host["offline"] is True, "guest still running")
        # Preserve failed target observations even when the row must stop.
        inventory.save(folder / (stage + ".json"), rows + [host])
        if stage == "cut":
            cut_row = rows[-1]
            disk = host["disk"]
            require(host["fresh"] is True and re.fullmatch("[0-9a-f]{64}", disk)
                    and host["power_cut"] is (fault == "power"), "bad cut evidence")
            require(disk not in seen, "clone reused")
            seen.add(disk)
            sequence = rows[0]["sequence"]
            require(type(sequence) is int and sequence > 21525
                    and all(r["sequence"] == sequence for r in rows), "different release")
            if baseline == 21233 and fault == "power":
                require(rows[0].get("both_agents") is True, "missing both stock agents")
            if fault != "power":
                require(type(rows[-1]["status"]) is int and rows[-1]["status"] > 0,
                        "no job failure observed")
                if route != "held" and fault in ("full", "inodes"):
                    check_pressure(rows[-1], fault)
                if route == "held" and fault in cuts.EXHAUSTION:
                    require(rows[-1]["enospc"] == fault and rows[-1]["receipt_under_pressure"] is True,
                            "missing exhaustion proof")
                sample = rows[-1]["product"]
                check_product(sample, "legacy")
                if route == "incomplete":
                    require(sample["pending"] is True, "incomplete undo not exercised")
                    require(rows[-1].get("outcome_blocked") is True, "missing outcome fault")
        require(host["disk"] == disk, "guest replaced")
        if stage != "cut":
            require(rows[0]["baseline"] == baseline, "different baseline")
        if route == "cleanup":
            row = rows[0]
            check_product(row["product"], "candidate")
            require(row["product"]["pending"] is False and row["baseline"] == baseline
                    and row["sequence"] == sequence and re.fullmatch("[0-9a-f]{64}", row["proof"])
                    and re.fullmatch("[0-9a-f]{32}", row["boot"]), "bad kept proof")
            if stage == "cut":
                require(row["reserved"] is True, "missed reserve window")
                first_boot, snapshot = row["boot"], row["proof"]
                continue
            require(row["boot"] != first_boot and row["cleaned"] is True
                    and row["proof"] == snapshot, "kept write or cleanup lost")
            return dict(**fields, disk=disk, sequence=sequence, retry=False, kept=True, ok=True)
        if route == "held":
            row = rows[-1]
            if fault == "idle":
                require(all(r.get("idle_voice") is True for r in rows), "missing idle voice proof")
            check_product(row["product"], "legacy")
            require(all(row["parts"].get(name) is True
                        for name in ("voice", "light", "expression", "body")), "missing live part")
            require(row["product"]["pending"] is False and row["automatic_retry"] is False
                    and all(row[k] is True for k in ("reported", "stopped", "preserved", "forgotten")),
                    "missing held evidence")
            if fault in cuts.EXHAUSTION:
                require(row["reminder"] is True and re.fullmatch("[0-9a-f]{64}", row["proof"]),
                        "missing reminder or receipt")
                require(re.fullmatch("[0-9a-f]{32}", row["boot"]), "invalid boot")
                if stage == "cut":
                    first_boot = row["boot"]
                    snapshot = row["proof"]
                    continue
                require(row["proof"] == snapshot and row["rebooted"] is True
                        and row["boot"] != first_boot, "held state did not survive reboot")
            return dict(**fields, disk=disk, sequence=sequence, retry=False, held=True, ok=True)
        if stage == "recover":
            check_product(rows[0]["product"], "legacy")
            require(rows[0]["ok"] is True and rows[0]["product"]["pending"] is False,
                    "unfinished recovery")
            # Keep both observations before refusing conflicting evidence.
            check_reversal_trace(cut_row)
            if step == "kept":
                check_product(rows[0]["kept"], "candidate")
        if stage == "audit":
            require(rows[0]["integrity"] is True and rows[0]["entries"] > 0
                    and rows[0]["tables"] > 0, "incomplete inventory")
            snapshot = host["snapshot"]
            require(re.fullmatch("[0-9a-f]{64}", snapshot), "missing offline snapshot")
            matched = rows[0]["ok"] is True
        if stage == "retry":
            check_product(rows[0]["product"], "candidate")
            require(rows[0]["product"].get("pending") is False, "unfinished retry")
            require(host["before_boot"] == snapshot, "retry disk differs from audit")
            require(rows[0]["ok"] is True and rows[0]["sequence"] == sequence, "retry failed")
    return dict(**fields, disk=disk, sequence=sequence, retry=True, ok=matched)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="mode", required=True)
    for mode in ("inside", "seed"):
        p = sub.add_parser(mode)
        p.add_argument("stage", choices=STAGES)
        p.add_argument("case")
        p.add_argument("pin")
        p.add_argument("nonce")
        if mode == "seed":
            p.add_argument("folder", type=Path)
    p = sub.add_parser("run")
    p.add_argument("case", choices=["all", *dict(cuts.cases())])
    p.add_argument("pin")
    p.add_argument("folder", type=Path)
    p.add_argument("driver", type=Path)
    args = parser.parse_args()
    try:
        if args.mode == "inside":
            inside(args.stage, args.case, args.pin, args.nonce)
        elif args.mode == "seed":
            seed(args.folder, args.stage, args.case, args.pin, args.nonce)
        else:
            args.folder.mkdir(mode=0o700, exist_ok=True)
            seen = set()
            for name in (dict(cuts.cases()) if args.case == "all" else [args.case]):
                result = run_row(name, args.pin, args.folder / name, args.driver.resolve(strict=True), seen)
                print(json.dumps(result, sort_keys=True), flush=True)
                if not result["ok"]:
                    return 1
    except guest.UntrustedScheduleClock:
        cuts.event("uncovered", case=args.case, reason="schedule-clock-untrusted")
        return 2
    except (OSError, ValueError, KeyError, TypeError, AttributeError, subprocess.SubprocessError,
            inventory.sqlite3.Error, RecursionError):
        cuts.event("uncovered", case=args.case)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
