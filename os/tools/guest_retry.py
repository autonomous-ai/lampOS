"""Retry one recovered cut on the same disposable guest after the host audit."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys

import guest_cuts as cuts
import guest_migration as guest


def before_moving(baseline, case, phase):
    # A stale reversal can carry the same release and original state.
    # Match the actual scheduled cut before allowing a missing or older journal.
    cut = dict(cuts.cases()).get(case)
    if cut is None or cut[0] != baseline:
        return False
    _, route, step, _ = cut
    return (route, step, phase) in {
        ("forward", "programs", "Programs"),
        ("forward", "parking", "Parking"),
        ("forward", "stopping", "Stopping"),
        ("early", "outcome", "Stopping"),
    }


def retry(baseline, pin, case):
    guest.require(baseline in (21233, 21434) and re.fullmatch("[a-z0-9-]+", case)
                  and re.fullmatch("[0-9a-f]{64}", pin), "invalid retry arguments")
    manifest, host = guest.inputs(pin)
    records = guest.RECORDS
    reversed_job = guest.read(records / "migration-reversed.json")
    old = reversed_job["old"]
    installed = old["installed"]
    guest.require(guest.sha(reversed_job["release"].encode()) == pin
                  and reversed_job["phase"] in ("Programs", "Parking", "Stopping", "Graph", "Settings", "Switch")
                  and installed["sequence"] == baseline
                  and re.fullmatch("[0-9a-f]{40}", installed["commit"])
                  and guest.read(records / "state.json") == old,
                  "wrong reversal or restored state")
    units = Path("/etc/systemd/system")
    guest.require((units / "lampos.target").is_file()
                  and not any(os.path.lexists(path) for path in (
                      units / "pai.target", units / ".lampos-rename-fence",
                      records / "migration-active.json", records / "migration-kept.json",
                      records / "migration-held.json")),
                  "unfinished reversal")
    # Stopping spans the first store moves. Only a cut before Moving can
    # legitimately lack a retired data journal from this release.
    journal = records / "rename-data.json"
    early = before_moving(baseline, case, reversed_job["phase"])
    if os.path.lexists(journal):
        data = guest.read(journal)
        # transaction::withdraw and retire::withdrawn both save Reversed.
        # Only the second write has retired the private move receipts.
        guest.require(data["phase"] == "Reversed" and guest.retired_moves(data)
                      and data.get("items") == [] and data.get("secret") == [0] * 32
                      and data.get("accounts") is None
                      and data.get("people") == dict(scopes={}, days=None, mirror=None, faces=None)
                      and type(data["sequence"]) is int
                      and (data["sequence"] == manifest["sequence"]
                           or early and 0 < data["sequence"] < manifest["sequence"]),
                      "unfinished data reversal")
    else:
        guest.require(early, "missing data reversal")

    prior = guest.switch(pin, manifest, host, expected=old)
    kept = guest.read(records / "migration-kept.json")
    guest.require(kept["phase"] == "Switch" and kept["old"] == old and prior == installed,
                  "retry committed from a different baseline")
    return dict(case=case, baseline=baseline, envelope_sha256=pin,
                sequence=manifest["sequence"], ok=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=int)
    parser.add_argument("pin")
    parser.add_argument("case")
    args = parser.parse_args()
    try:
        print(json.dumps(retry(args.baseline, args.pin, args.case)))
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode if error.returncode > 0 else 1)
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        sys.exit("guest retry refused or receipt incomplete")
