"""Record both product targets at the end of each live cut-matrix stage."""
import subprocess

import guest_cuts as cuts
from guest_migration import require


def observe(stage, fields, switched=False):
    # is-active prints one state per argument. Its aggregate exit code alone
    # cannot distinguish one active target from two.
    result = subprocess.run(
        ["systemctl", "is-active", "lampos.target", "pai.target"],
        capture_output=True, text=True, timeout=15, check=False,
    )
    states = result.stdout.splitlines()
    require(len(states) == 2 and result.returncode in (0, 3), "target observation unavailable")
    cuts.event("targets", stage=stage, legacy=states[0], renamed=states[1], **fields)
    validate(dict(stage=stage, legacy=states[0], renamed=states[1]), stage, switched)


def validate(row, stage, switched):
    expected = ("inactive", "active") if switched else ("active", "inactive")
    require(row["stage"] == stage and (row["legacy"], row["renamed"]) == expected,
            "expected exactly the selected product target active")
