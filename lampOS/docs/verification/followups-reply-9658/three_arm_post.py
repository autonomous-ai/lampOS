"""Friday's three-arm result post for #9658, in one command after the run (numbers
only): the sealed kit's own readers, unchanged.

    python3.12 -I three_arm_post.py KIT RUN_DIR [QUALITY.json] > three-arm-post.md

RUN_DIR is friday_run.py's output folder (ledger.jsonl, summary.json, segments/).
It reads every case with friday_cases.report (the kit folder beside this one), then
renders the post with friday_report.render: the measure the run allows (here the
answer's first sound, a wait sound skipped, with the cue-counted number beside it),
the arm the posted rule chooses, and REACHED or MISSED against 2.2 s on >= 30
replies. QUALITY is the judges' file once it exists. It also writes
friday-cases.json beside the post's input for goal_row.py.

KIT is the SEALED Friday kit folder (second/9658-friday-kit at 1b10d291e5,
lampOS/docs/verification/friday-acoustic-pairs-9658): its SHA256SUMS must hash to
SEALED, so the readers are the ones read and sealed, never this branch's older copy.
"""

import hashlib
import importlib
import json
import sys
from pathlib import Path

SEALED = "0c2895c49d47821803d0026b5ab1514379365a400d0327cfff007709ca4308ef"


def sealed_kit(kit):
    """The sealed kit's readers, imported from KIT once its SHA256SUMS is the sealed one."""
    kit = Path(kit).resolve()
    sums = kit / "SHA256SUMS"
    if not sums.is_file() or hashlib.sha256(sums.read_bytes()).hexdigest() != SEALED:
        raise SystemExit("not the sealed Friday kit: SHA256SUMS differs")
    sys.path.insert(0, str(kit))
    return kit, importlib.import_module("friday_cases"), importlib.import_module("friday_report")


def post(kit, run, quality=None):
    kit, friday_cases, friday_report = sealed_kit(kit)
    cases = friday_cases.report(run, kit)
    (run / "friday-cases.json").write_text(json.dumps(cases))
    summary = json.loads((run / "summary.json").read_text())
    ledger = [json.loads(line) for line in (run / "ledger.jsonl").read_text().splitlines()]
    return friday_report.render(summary, ledger, cases, None, quality)


if __name__ == "__main__":
    kit, run = sys.argv[1], Path(sys.argv[2])
    quality = json.loads(Path(sys.argv[3]).read_text()) if len(sys.argv) > 3 else None
    print(post(kit, run, quality))
