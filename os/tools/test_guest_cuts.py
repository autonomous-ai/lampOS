"""Offline journal, fault and adapter tests. Never run an injector on the test host."""
import errno
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import guest_cuts as c
import guest_faults as faults
import guest_matrix as matrix

PIN = c.entry.sha(b"release")
OLD = dict(sequence=21233, commit="b" * 40)
NEW = dict(sequence=21609, commit="f" * 40)
NONCE = "a" * 32
CASE = "21233-forward-programs-power"
DISK = "e" * 64


class Cuts(unittest.TestCase):
    def test_cross_product_and_distinct_recovery_orders(self):
        rows = dict(c.cases())
        self.assertEqual(len(rows), 248)
        for base in (21233, 21434):
            for fault in c.FAULTS:
                group = [(r, s) for b, r, s, f in rows.values() if b == base and f == fault]
                self.assertEqual(len(group), 31)
                self.assertIn(("early", "outcome"), group)
                self.assertIn(("back", "republished"), group)
        self.assertEqual(c.RESTORE, ("restoring", "withdrawing", "old-state", "reversed", "outcome"))
        self.assertEqual(c.ROUTES["abort"][1][0:2], ("old-state", "reversing"))

    def test_verified_seals_pin_and_prior(self):
        def classify(name, obj, back=False):
            return c.classify(name, obj, PIN, OLD, NEW, back)
        data = dict(version=1, phase="Verified", sequence=21609, graph=None)
        self.assertEqual(classify(c.DATA, data), "verified")
        with self.assertRaises(ValueError):
            classify(c.DATA, dict(data, accounts=PIN))
        data["graph"] = PIN
        self.assertEqual(classify(c.DATA, data), "pinned")
        self.assertEqual(classify(c.DATA, dict(data, accounts=PIN)), "accounts")
        for bad in (dict(data, sequence=17), dict(data, graph="x")):
            with self.assertRaises(ValueError):
                classify(c.DATA, bad)
        job = dict(phase="Switch", release="release", old=dict(installed=OLD))
        self.assertEqual(classify(c.ACTIVE, job), "switch")
        self.assertEqual(classify(c.ACTIVE, job, True), "republished")
        self.assertEqual(classify(c.KEPT, job), "kept")
        self.assertEqual(classify(c.UNDONE, job), "outcome")
        self.assertEqual(classify(c.STATE, dict(installed=NEW, previous=OLD)), "new-state")
        with self.assertRaises(ValueError):
            classify(c.ACTIVE, dict(job, release="another"))
        with self.assertRaises(ValueError):
            classify(c.STATE, dict(installed=NEW, previous=NEW))

    def test_event_loss_or_coalescing_cannot_be_credited(self):
        def record(name):
            return struct.pack("=iIII", 1, 128, 1, len(name) + 1) + name.encode() + b"\0"
        self.assertEqual(c.moved(record("unrelated") + record(c.DATA)), [c.DATA])
        with self.assertRaises(ValueError):
            c.moved(struct.pack("=iIII", -1, 0x4000, 0, 0))
        with patch.object(c, "changes", side_effect=[[c.DATA], [c.DATA]]), \
                patch.object(c.select, "select", return_value=([1], [], [])), \
                patch.object(c.os, "waitpid", return_value=(1, 0)), patch.object(c.os, "WIFSTOPPED", return_value=True), \
                patch.object(c.subprocess, "Popen") as proc:
            proc.poll.return_value = None
            with self.assertRaisesRegex(ValueError, "coalesced"):
                c.stop_at(proc, 1, ["verified"], (PIN, OLD, NEW), False)

    def test_no_fault_without_guest_and_no_unobserved_start(self):
        for fault in ("full", "start", "damaged"):
            with patch.object(c.entry, "synthetic", return_value="other"):
                with self.assertRaises(ValueError):
                    faults.inject(fault, "forward", "graph", 21609)
        with tempfile.TemporaryDirectory() as root, patch.object(faults, "Path", return_value=Path(root)), \
                patch.object(faults, "command", return_value=b"Result=success"):
            with faults.failed_start(False) as verify:
                with self.assertRaises(ValueError):
                    verify()
            self.assertEqual(list(Path(root).iterdir()), [])

    def test_enospc_must_be_observed(self):
        with tempfile.TemporaryDirectory() as root, patch.object(c.entry, "RECORDS", Path(root).resolve()), \
                patch.object(faults, "Path", return_value=Path(root)), patch.object(faults.os, "statvfs") as fs, \
                patch.object(faults.os, "posix_fallocate", create=True) as allocate:
            fs.return_value.f_bfree = 2
            fs.return_value.f_frsize = 4096
            with self.assertRaises(ValueError):
                with faults.full():
                    self.fail("allocation succeeded")
            allocate.side_effect = [None, None, OSError(errno.ENOSPC, "full")]
            with faults.full() as verify:
                verify()

    def test_seed_has_no_unvalidated_shell_argument(self):
        with tempfile.TemporaryDirectory() as tmp:
            for stage in matrix.STAGES:
                path = Path(tmp) / stage
                matrix.seed(path, stage, CASE, PIN, NONCE)
                subprocess.run(["sh", "-n", path / "check.sh"], check=True)
                self.assertTrue((path / "guest_retry.py").is_file())
            with self.assertRaises(ValueError):
                matrix.seed(Path(tmp) / "bad", "cut", CASE, PIN, "$(false)")

    def test_replay_wrong_disk_or_missing_power_proof_refused(self):
        fields = matrix.key(CASE, PIN, NONCE)
        with self.assertRaises(ValueError):
            matrix.events(b"PAI-CUT {}", fields, ["boundary"])
        with self.assertRaises(ValueError):
            matrix.events(b"", fields, ["boundary"])
        for changed in ("disk", "snapshot", "power", "drift", "dark", "both", "missing", "none"):
            def run(args, **kwargs):
                _, stage, case, pin, nonce, _ = args
                host = dict(event="host", stage=stage, disk=DISK, offline=True,
                            fresh=True, power_cut=changed != "power", snapshot=PIN, before_boot=PIN)
                if changed == "disk" and stage == "recover":
                    host["disk"] = "d" * 64
                if changed == "snapshot" and stage == "retry":
                    host["before_boot"] = DISK
                row = dict(event="boundary" if stage == "cut" else stage,
                           sequence=21609, baseline=21233, entries=22, integrity=True,
                           tables=34, ok=stage != "audit" or changed != "drift")
                items = [row, host]
                if stage in ("recover", "retry") and changed != "missing":
                    items.insert(0, dict(event="targets", stage=stage,
                                         legacy="active" if stage == "recover" else "inactive",
                                         renamed="active" if stage == "retry" else "inactive"))
                    if changed == "dark":
                        items[0]["legacy"] = "inactive"
                    if changed == "both":
                        items[0]["renamed"] = "active"
                data = "".join("PAI-CUT " + json.dumps(dict(item, **matrix.key(case, pin, nonce)))
                               + "\n" for item in items)
                return subprocess.CompletedProcess(args, 0, data.encode())

            with tempfile.TemporaryDirectory() as tmp, patch.object(matrix.subprocess, "run", run):
                path = Path(tmp) / "case"
                if changed in ("none", "drift"):
                    result = matrix.run_row(CASE, PIN, path, "driver", set())
                    self.assertEqual(result["ok"], changed == "none")
                    self.assertTrue(result["retry"])
                else:
                    with self.assertRaises(ValueError):
                        matrix.run_row(CASE, PIN, path, "driver", set())


def linux_publication_probe():
    # A real Linux inotify and stop/resume test, with a disposable local writer.
    with tempfile.TemporaryDirectory() as tmp, patch.object(c.entry, "RECORDS", Path(tmp)):
        command = [sys.executable, "-c", """
import json, os, sys, time
from pathlib import Path
root = Path(sys.argv[1])
for phase in ['Programs', 'Graph']:
    stage = root / 'stage'
    stage.write_text(json.dumps(dict(phase=phase, old=dict(installed=json.loads(sys.argv[2])), release='release')))
    os.replace(stage, root / 'migration-active.json')
    time.sleep(0.5)
""", tmp, json.dumps(OLD)]
        with c.child(command) as (proc, fd):
            c.stop_at(proc, fd, ["programs", "graph"], (PIN, OLD, NEW), False)
            proc.send_signal(c.signal.SIGCONT)
            assert proc.wait(timeout=5) == 0


if sys.platform == "linux":
    Cuts.test_linux_publication = staticmethod(linux_publication_probe)


if __name__ == "__main__":
    unittest.main()
