"""Re-read a three-arm run's answer stages after the run (#9658, 12 Dec): friday_run
read each case's `answer_stages` seconds after the case, and 158 of 159 came back
empty. The voice's session files keep them, so they're read again now, per case,
and a copy of the run is written with them for three_arm_post.py.

    python3.12 -I restage.py RUN OUT --ssh "<the lamp-root-ssh wrapper>" --case-stages <kit>/case_stages.py

For each played case, its block's invocation comes from cases/NNN-before.json and
its start from the ledger's play_start_ns (less 2 s, as friday_run took its time
just before the play). case_stages.py runs on the lamp from stdin and prints numbers
only (turn, decided_at_us, cue_ms, first_answer_audio_ms). A case's own records are
those from its start, less those from the next case's start in the same block. OUT
is RUN copied, with only ledger.jsonl's answer_stages replaced. Prints counts only.

It refuses, writing nothing, unless the lamp's boot_id now is every played case's
receipt `system_boot`: case_stages.py maps the start to monotonic time with the
lamp's clock now, which a reboot since the run would make wrong without an error
(Reviewer 1's P2). The 2 s lead stands in for friday_run's own case time (taken
before the arm check and the recorder start, not in the ledger): a case's answer
landing within 2 s of the next case's play would be counted to the next case.
"""

import argparse
import json
import re
import shlex
import shutil
import subprocess
import sys
from collections import Counter
from pathlib import Path

LEAD_S = 2


def cases(run):
    """(attempt, arm, invocation, since_s, system_boot) for every played case, in play order."""
    rows = []
    for line in (run / "ledger.jsonl").read_text().splitlines():
        case = json.loads(line)
        if not case.get("played"):
            continue
        n = case["attempt"]
        receipt = json.loads((run / "cases" / f"{n:03d}-before.json").read_text())
        if not re.fullmatch("[a-f0-9]{32}", receipt["invocation"]):
            raise SystemExit("a receipt's invocation isn't 32 hex characters")
        rows.append((n, case["arm"], receipt["invocation"], case["play_start_ns"] // 1_000_000_000 - LEAD_S,
                     receipt["system_boot"]))
    return sorted(rows, key=lambda r: r[3])


def minus(mine, later):
    """`mine` less one copy of each record in `later`."""
    left = Counter(json.dumps(r, sort_keys=True) for r in later)
    out = []
    for r in mine:
        key = json.dumps(r, sort_keys=True)
        if left[key]:
            left[key] -= 1
        else:
            out.append(r)
    return out


def restage(run, out, read, boot_now):
    """Write OUT with each played case's stages read again; `read(invocation, since_s)`,
    `boot_now` the lamp's boot_id as it is."""
    rows = cases(run)
    if {r[4] for r in rows} != {boot_now}:
        raise SystemExit("the lamp has booted since the run (or the receipts disagree): nothing written")
    cache = {}

    def once(inv, since):
        if (inv, since) not in cache:
            cache[(inv, since)] = read(inv, since)
        return cache[(inv, since)]

    stages = {}
    for i, (n, _, inv, since, _) in enumerate(rows):
        nxt = next((r for r in rows[i + 1:] if r[2] == inv), None)
        mine = once(inv, since)
        stages[n] = minus(mine, once(inv, nxt[3])) if nxt else mine
    shutil.copytree(run, out)
    lines = []
    for line in (run / "ledger.jsonl").read_text().splitlines():
        case = json.loads(line)
        if case["attempt"] in stages:
            case["answer_stages"] = stages[case["attempt"]]
        lines.append(json.dumps(case))
    (out / "ledger.jsonl").write_text("\n".join(lines) + "\n")
    counts = Counter()
    for n, arm, _, _, _ in rows:
        counts[(arm, "with_stages" if stages[n] else "empty")] += 1
    return {f"{arm} {kind}": count for (arm, kind), count in sorted(counts.items())}


def lamp_boot(ssh):
    done = subprocess.run([*shlex.split(ssh), "cat /proc/sys/kernel/random/boot_id"],
                          capture_output=True, timeout=30)
    if done.returncode:
        raise SystemExit(f"boot_id unread ({done.returncode})")
    return done.stdout.decode().strip()


def lamp_reader(ssh, source):
    def read(invocation, since_s):
        done = subprocess.run(
            [*shlex.split(ssh), f"python3 -I - {invocation} {int(since_s)}"],
            input=source, capture_output=True, timeout=60,
        )
        if done.returncode:
            raise SystemExit(f"case_stages failed ({done.returncode})")
        stages = json.loads(done.stdout)["stages"]
        if not isinstance(stages, list):
            raise SystemExit("case_stages printed no list")
        return stages
    return read


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("run", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--ssh", required=True)
    parser.add_argument("--case-stages", type=Path, required=True)
    args = parser.parse_args(argv)
    if args.out.exists():
        raise SystemExit("OUT exists: give a new folder")
    counts = restage(args.run, args.out, lamp_reader(args.ssh, args.case_stages.read_bytes()),
                     lamp_boot(args.ssh))
    print(json.dumps(counts, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
