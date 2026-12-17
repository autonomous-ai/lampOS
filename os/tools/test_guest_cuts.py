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
import guest_held as held

PIN = c.entry.sha(b"release")
OLD = dict(sequence=21233, commit="b" * 40)
NEW = dict(sequence=21609, commit="f" * 40)
NONCE = "a" * 32
CASE = "21233-forward-programs-power"
DISK = "e" * 64


class Cuts(unittest.TestCase):
    def test_move_needs_one_pinned_inode_and_no_stale_public_alias(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            old, new = "var/lib/private/lampapp-demo", "var/lib/private/paiapp-demo"
            (root / old).mkdir(parents=True)
            info = (root / old).stat()
            data = dict(phase="Moving", moves=dict(absent=list(c.catalog())),
                        items=[dict(old=old, new=new, original=[info.st_dev, info.st_ino])])
            c.check_locations(root, data, "move")
            (root / old).rename(root / new)
            data["phase"] = "Verified"
            c.check_locations(root, data, "move")
            data["phase"] = "Reversing"
            c.check_locations(root, data, "abort")
            with self.assertRaises(ValueError):
                c.check_locations(root, data, "move")
            data["phase"] = "Verified"
            alias = root / "var/lib/lampapp-demo"
            alias.symlink_to("private/lampapp-demo")
            with self.assertRaises(ValueError):
                c.check_locations(root, data, "move")
            alias.unlink()
            (root / old).mkdir()
            with self.assertRaises(ValueError):
                c.check_locations(root, data, "move")
            (root / new).rmdir()
            data["phase"] = "Reversed"
            with self.assertRaises(ValueError):
                c.check_locations(root, data, "move")

    def test_deleted_app_has_no_dangling_alias_in_either_direction(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            old = "var/lib/lampos-memory"
            missing = c.catalog()
            new = missing.pop(old)
            deleted = "var/lib/private/lampapp-demo"
            for phase, source in (("Restoring", new), ("Reversed", old)):
                path = root / source
                path.mkdir(parents=True)
                info = path.stat()
                data = dict(phase=phase, items=[dict(old=old, new=new, original=[info.st_dev, info.st_ino])],
                            moves=dict(absent=[*missing, deleted]))
                c.check_locations(root, data, "back")
                for name in ("lampapp-demo", "paiapp-demo"):
                    link = root / "var/lib" / name
                    link.symlink_to("private/" + name)
                    for absent in ([*missing, deleted], list(missing)):
                        with self.assertRaises(ValueError):
                            c.check_locations(root, dict(data, moves=dict(absent=absent)), "back")
                    link.unlink()
                c.check_locations(root, data, "back")
                path.rmdir()

    def test_complete_inventory_required_before_credit(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            items = []
            missing = c.catalog()
            for part in ("memory", "eyes"):
                old = "var/lib/lampos-" + part
                (root / old).mkdir(parents=True)
                info = (root / old).stat()
                items.append(dict(old=old, new=missing.pop(old), original=[info.st_dev, info.st_ino]))
            data = dict(phase="Moving", items=items, moves=dict(absent=list(missing)))
            c.check_locations(root, data, "move")
            for bad in ([], items[:1], [items[0]]*2, items + items[:1],
                        [items[0], dict(items[1], new=items[0]["new"])]):
                with self.assertRaises(ValueError):
                    c.check_locations(root, dict(data, items=bad), "move")
            for phase in ("Moving", "Committed", "Restoring", "Withdrawing"):
                with self.assertRaises(ValueError):
                    c.check_locations(root, dict(phase=phase, items=[], moves={}), "move")
            for path in ("var/lib/lampos-tasks", "var/lib/pai-tasks", "var/lib/private/paiapp-demo"):
                (root / path).mkdir(parents=True)
                with self.assertRaises(ValueError):
                    c.check_locations(root, data, "move")
                (root / path).rmdir()
            retired = dict(version=2, phase="Reversed", items=[], secret=[0]*32,
                           moves=dict(absent=[], parents={}, aliases={}, links=dict(entries=[])),
                           people=dict(scopes={}, days=None, mirror=None, faces=None))
            c.check_locations(root, retired, "move")
            with self.assertRaises(ValueError):
                c.check_locations(root, dict(retired, secret=[1]*32), "move")

    def test_cross_product_and_distinct_recovery_orders(self):
        rows = dict(c.cases())
        excluded = dict(c.cases(unsupported=True))
        self.assertEqual((len(rows), len(excluded)), (350, 48))
        self.assertFalse(rows.keys() & excluded.keys())
        for base in c.BASELINES:
            self.assertIn(f"{base}-incomplete-old-state-full", rows)
            for route, (_, steps) in c.ROUTES.items():
                for step in steps:
                    for fault in (("full", "inodes") if route == "incomplete" else c.FAULTS):
                        target = excluded if step in ("kept", "outcome") and fault != "power" else rows
                        self.assertIn(f"{base}-{route}-{step}-{fault}", target)
        self.assertEqual(c.RESTORE[-3:], ("reversed", "retired", "outcome"))
        self.assertEqual(c.ROUTES["back"][1][:3], ("republished", "reacquired", "restoring"))

    def test_staging_seal_precedes_graph_and_accounts(self):
        self.assertEqual(c.FORWARD, ("programs", "parking", "stopping", "moving", "verified",
                                    "pinned", "graph", "accounts", "settings", "switch-owned",
                                    "committed", "switch-released", "new-state", "kept"))
        for route, last in [("early", "stopping"), ("move", "moving"), ("abort", "switch-owned"),
                            ("incomplete", "switch-owned"), ("committed", "committed")]:
            self.assertEqual(c.ROUTES[route][0][-1], last)
        for phase in ("Parking", "Stopping", "Graph"):
            job = dict(phase=phase, release="release", old=dict(installed=OLD))
            self.assertEqual(c.classify(c.ACTIVE, job, PIN, OLD, NEW, False), phase.lower())
            with self.assertRaises(ValueError):
                c.classify(c.ACTIVE, job, PIN, OLD, NEW, True)

    def test_replay_rejects_old_graph_order_and_missing_publications(self):
        from unittest.mock import Mock

        def job(phase):
            return c.ACTIVE, dict(phase=phase, release="release", old=dict(installed=OLD))

        def data(phase, **seals):
            return c.DATA, dict(version=2, sequence=NEW["sequence"], moves={}, phase=phase, **seals)

        rows = [job("Programs"), job("Parking"), job("Stopping"), data("Moving"),
                data("Verified", graph=None), data("Verified", graph=PIN),
                job("Graph"), data("Verified", graph=PIN, accounts=PIN)]

        def observe(events):
            proc = Mock()
            proc.poll.return_value = None
            changes = [change for name, _ in events for change in ([name], [], [])]
            with tempfile.TemporaryDirectory() as tmp, patch.object(c.entry, "RECORDS", Path(tmp)), \
                    patch.object(c.select, "select", return_value=([1], [], [])), \
                    patch.object(c, "changes", side_effect=changes), \
                    patch.object(c.os, "waitpid", return_value=(1, 0)), \
                    patch.object(c.os, "WIFSTOPPED", return_value=True), \
                    patch.object(c, "check_locations"), \
                    patch.object(c.entry, "read", side_effect=[row for _, row in events]):
                c.stop_at(proc, 1, c.through("accounts"), (PIN, OLD, NEW), False)

        observe(rows)
        for invalid in ([rows[0], job("Graph")], rows[:1] + rows[2:], rows[:2] + rows[3:],
                        rows[:5] + rows[6:], rows[:6] + rows[7:]):
            with self.assertRaisesRegex(ValueError, "wrong journal boundary"):
                observe(invalid)

    def test_customer_power_first(self):
        rows = list(c.cases())
        power = [row for row in rows if row[1][0] == 21233 and row[1][-1] == "power"]
        self.assertEqual(len(power), 39)
        self.assertEqual(rows[:39], power)
        self.assertEqual([r[1][2] for r in power[:14]], list(c.FORWARD))
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in ("openclaw", "hermes"):
                wrapper = root / "usr/local/bin" / name
                unit = root / "etc/systemd/system" / f"lamp-{name}-gateway.service"
                for file in (unit, wrapper):
                    file.parent.mkdir(parents=True, exist_ok=True)
                    file.touch()
                wrapper.chmod(0o755)
                store = root / "var/lib" / f"lampos-{name}"
                store.mkdir(parents=True, mode=0o700)
                if name == "openclaw":
                    with self.assertRaises(ValueError):
                        c.customer_agents(root)
            self.assertTrue(c.customer_agents(root))
            unit.unlink()
            self.assertTrue(c.customer_agents(root))
            unit.symlink_to("missing")
            with self.assertRaises(ValueError):
                c.customer_agents(root)
            unit.unlink()
            for name in ("hermes", "openclaw"):
                wrapper = root / "usr/local/bin" / name
                store = root / "var/lib" / f"lampos-{name}"
                wrapper.chmod(0o644)
                with self.assertRaises(ValueError):
                    c.customer_agents(root)
                wrapper.chmod(0o755)
                store.rmdir()
                with self.assertRaises(ValueError):
                    c.customer_agents(root)
                store.symlink_to(root, target_is_directory=True)
                with self.assertRaises(ValueError):
                    c.customer_agents(root)
                store.unlink()
                store.mkdir(mode=0o700)
            unit.with_name("lamp-openclaw-gateway.service").unlink()
            with self.assertRaises(ValueError):
                c.customer_agents(root)

    def test_exhaustion_needs_receipt_and_same_disk_reboot(self):
        def run(args, **kwargs):
            _, stage, case, pin, nonce, _ = args
            cut = stage == "cut"
            host = dict(event="host", stage=stage, disk=DISK, offline=True, fresh=True, power_cut=False)
            if bad == "disk" and not cut:
                host["disk"] = PIN
            row = dict(event="held" if cut else "recover", baseline=21233, sequence=21609, status=1,
                       reported=True, stopped=True, preserved=True, forgotten=True, automatic_retry=False,
                       parts=dict(voice=True, light=True, expression=True, body=True),
                       product=dict(legacy="active", candidate="inactive", pending=False),
                       reminder=bad != "reminder", receipt_under_pressure=bad != "late",
                       enospc=fault if bad != "fault" else "unknown", rebooted=True,
                       proof=DISK if bad == "proof" and not cut else PIN,
                       boot=NONCE if cut or bad == "boot" else "b"*32)
            records = ([dict(event="boundary", sequence=21609)] if cut else []) + [row, host]
            data = "".join("PAI-CUT " + json.dumps(dict(item, **matrix.key(case, pin, nonce)))
                           + "\n" for item in records)
            return subprocess.CompletedProcess(args, 0, data.encode())

        for fault in c.EXHAUSTION:
            case = "21233-held-reacquired-" + fault
            for bad in ("late", "disk", "proof", "boot", "reminder", "fault", None):
                with tempfile.TemporaryDirectory() as tmp, patch.object(matrix.subprocess, "run", run):
                    path = Path(tmp) / "case"
                    if bad:
                        with self.assertRaises(ValueError):
                            matrix.run_row(case, PIN, path, "driver", set())
                    else:
                        result = matrix.run_row(case, PIN, path, "driver", set())
                        self.assertTrue(result["held"])
                        self.assertFalse(result["retry"])
                        self.assertTrue((path / "recover.json").is_file())

    def test_held_receipt_must_match_and_reserve_be_released(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(c.entry, "RECORDS", Path(tmp)), \
                patch.object(held, "HELD", Path(tmp) / "held"), patch.object(held, "RESERVE", Path(tmp) / "reserve"):
            self.assertFalse(held.receipt_written(PIN, OLD))
            held.HELD.write_text(json.dumps(dict(release="release", old=dict(installed=OLD),
                failure="copy failed", automatic_retry=False, held_units=[held.UNIT])))
            self.assertTrue(held.receipt_written(PIN, OLD))
            self.assertFalse(held.receipt_written(PIN, NEW))
            held.RESERVE.mkdir()
            self.assertFalse(held.receipt_written(PIN, OLD))

    def test_schedule_requires_trusted_clock_before_mutation(self):
        for state, error in [({"wall_trusted": False}, c.entry.UntrustedScheduleClock),
                             ({}, ValueError), ({"wall_trusted": 1}, ValueError)]:
            with patch.object(held, "schedule_call", return_value=state) as call:
                with self.assertRaises(error):
                    held.add_reminder(NONCE)
                call.assert_called_once_with(dict(op="status"))

    def test_untrusted_clock_reports_only_fixed_reason_and_never_credits_cut(self):
        case = "21434-held-reacquired-inodes"
        for module, args in ((c, [case, "--pin", PIN, "--nonce", NONCE]),
                             (matrix, ["inside", "cut", case, PIN, NONCE])):
            with patch.object(sys, "argv", ["driver", *args]), patch.object(
                    c.entry, "synthetic", return_value="lamp-f3a7"), patch.object(
                    c, "attempt", side_effect=c.entry.UntrustedScheduleClock("private")), patch.object(
                    c, "event") as event:
                self.assertEqual(module.main(), 2)
                event.assert_called_once_with("uncovered", case=case, reason="schedule-clock-untrusted")

    def test_schedule_after_switch(self):
        with patch.object(held, "schedule_call", side_effect=[
                dict(store_id=NONCE, revision=1, wall_trusted=True), dict(store_id=NONCE, revision=2)]) as call:
            held.add_reminder(NONCE)
            item = call.call_args.args[0]
            self.assertEqual(item["guard"]["revision"], 1)
        with tempfile.TemporaryDirectory() as tmp:
            db = Path(tmp).resolve() / "schedule.sqlite3"
            row = dict(request_id=NONCE, text=item["text"])
            with held.closing(held.sqlite3.connect(db)) as con:
                con.execute("create table state(singleton integer, snapshot blob)")
                con.execute("insert into state values(1, ?)", (json.dumps(dict(items=[row])).encode(),))
                con.commit()
            self.assertEqual(len(held.reminder_proof(NONCE, db, tmp)), 64)
            with self.assertRaises(ValueError):
                held.reminder_proof("other", db, tmp)

    def test_reverse_publications(self):
        def classify(phase, **extra):
            data = dict(version=2, moves=dict(absent=[], aliases={}, parents={}, links=dict(entries=[])), phase=phase, sequence=21609, **extra)
            return c.classify(c.DATA, data, PIN, OLD, NEW, True)
        for phase in ("Moving", "Restoring", "Withdrawing"):
            self.assertEqual(classify(phase), phase.lower())
        self.assertEqual(classify("Restoring", legacy_parents={"etc/lampOS": [0, 0]}), "restoring")
        self.assertEqual(classify("Restoring", legacy_parents={"etc/lampOS": [3, 9]}), "parents-pinned")
        with self.assertRaises(ValueError):
            classify("Restoring", legacy_parents={"etc/lampOS": [3, 9], "etc/lampOS/setup": [0, 0]})
        self.assertEqual(classify("Reversed", items=[{}]), "reversed")
        people = dict(scopes={}, days=None, mirror=None, faces=None)
        self.assertEqual(classify("Reversed", items=[], secret=[0]*32, people=people), "retired")
        with self.assertRaises(ValueError):
            classify("Reversed", items=[], secret=[1]*32, people=people)

    def test_one_product(self):
        for states in ("active inactive", "inactive active", "active active", "inactive inactive",
                       "active activating", "active"):
            response = subprocess.CompletedProcess([], 0, "\n".join(states.split()))
            with patch.object(c.subprocess, "run", return_value=response):
                if states == "active inactive":
                    matrix.check_product(c.product(), "legacy")
                else:
                    with self.assertRaises(ValueError):
                        matrix.check_product(c.product(), "legacy")

    def test_kept_alias_requires_both_canonical_ids_and_the_expected_link(self):
        def response(text):
            return subprocess.CompletedProcess([], 0, text)
        active = response("active\nactive\n")
        new = response("Id=pai.target\nActiveState=active\n")
        old = response("ActiveState=active\nId=lampos.target\n")
        for first, second, link, ok in (
                (new, new, "pai.target", True), (old, new, "pai.target", False),
                (new, old, "pai.target", False), (old, old, "pai.target", False),
                (new, new, "other.target", False)):
            with patch.object(c.subprocess, "run", side_effect=[active, first, second]), \
                    patch.object(Path, "is_symlink", return_value=True), \
                    patch.object(c.os, "readlink", return_value=link):
                sample = c.product()
            if ok:
                matrix.check_product(sample, "candidate")
            else:
                with self.assertRaises(ValueError):
                    matrix.check_product(sample, "candidate")
            with self.assertRaises(ValueError):
                matrix.check_product(sample, "legacy")
        with patch.object(c.subprocess, "run", side_effect=[active, new, response("Id=pai.target")]):
            with self.assertRaises(ValueError):
                c.product()

    def test_hold_blocks_explicit_return_and_conflicting_reversal(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(c.entry, "RECORDS", Path(tmp)), \
                patch.object(c.entry, "restore") as restore, patch.object(c, "product", return_value={}):
            root = Path(tmp)
            (root / c.HELD).symlink_to("missing")
            (root / c.KEPT).touch()
            self.assertFalse(matrix.recovered(PIN, 21233, "kept")["ok"])
            restore.assert_not_called()
            (root / c.KEPT).unlink()
            (root / c.UNDONE).touch()
            with patch.object(matrix.os.path, "lexists", side_effect=[False, True]):
                self.assertFalse(matrix.recovered(PIN, 21233, "reacquired")["ok"])

    def test_recovery_labels_never_relay_messages_or_mix_other_units(self):
        unit = "physical-migration-recovery.service"
        rows = [{"_PID": "1", "UNIT": unit, "EXIT_CODE": "exited", "UNIT_RESULT": "exit-code"},
                {"_SYSTEMD_UNIT": unit, "MESSAGE": "private, legacy restart unconfirmed ("
                 "systemctl start private.service: private)"},
                {"_SYSTEMD_UNIT": unit, "MESSAGE": "legacy restart unconfirmed ("
                 "no advancing legacy ring evidence)"},
                {"_SYSTEMD_UNIT": "other", "MESSAGE": "legacy restart unconfirmed ("
                 "required unit did not start: private)"},
                {"_SYSTEMD_UNIT": unit, "MESSAGE": [1, 2]}]
        with patch.object(matrix.subprocess, "run") as run:
            run.return_value.stdout = b"\n".join(json.dumps(row).encode() for row in rows)
            self.assertEqual(matrix.recovery_labels(),
                             ["exited", "failed", "restart-unconfirmed", "ring", "start", "unit-output"])
            self.assertIn("--boot=0", run.call_args.args[0])
            run.return_value.stdout = b""
            self.assertEqual(matrix.recovery_labels(), ["no-evidence"])
            run.return_value.stdout = b"private"
            self.assertEqual(matrix.recovery_labels(), ["unavailable"])
            run.side_effect = subprocess.TimeoutExpired("journalctl", 5)
            self.assertEqual(matrix.recovery_labels(), ["unavailable"])

    def test_failed_start_reports_fixed_categories_without_unit_or_stderr(self):
        for args, labels in (
                ("lamp-voice.service did not finish within 30 s)",
                 {"start-blocking", "start-voice", "start-timeout"}),
                ("--no-block -- private@42.socket: exit status: 5: Unit private not found.)",
                 {"start-queued", "start-socket", "start-exit", "start-missing"}),
                ("lampos.target: exit status: 1: A dependency job for private failed.)",
                 {"start-blocking", "start-target", "start-exit", "start-dependency"}),
                ("lamp-private.service: exit status: 1: private)",
                 {"start-blocking", "start-other-service", "start-exit"}),
                ("private.service: malformed private)", set())):
            with self.subTest(args=args), patch.object(matrix.subprocess, "run") as run:
                run.return_value.stdout = json.dumps({
                    "_SYSTEMD_UNIT": "physical-migration-recovery.service",
                    "MESSAGE": "private, legacy restart unconfirmed (systemctl start " + args,
                }).encode()
                self.assertEqual(matrix.recovery_labels(),
                                 sorted({"start", "unit-output", "restart-unconfirmed"} | labels))
                run.assert_called_once()

    def test_unfinished_recovery_records_dark_guest(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(c.entry, "RECORDS", Path(tmp)), \
                patch.object(matrix.time, "sleep"), patch.object(c, "product", return_value={
                    "pending": True, "legacy": "inactive", "candidate": "inactive"}):
            with patch.object(matrix, "recovery_labels", return_value=["unavailable"]):
                result = matrix.recovered(PIN, 21233, "old-state")
            self.assertEqual(result["recovery_labels"], ["unavailable"])
            self.assertFalse(result["ok"])
            self.assertTrue(result["product"]["pending"])

    def test_pressure_sample_precedes_cleanup_but_host_signal_follows_sync(self):
        from contextlib import contextmanager, nullcontext
        from unittest.mock import Mock

        for fault in ("full", "inodes"):
            for fail in ("", "cleanup", "sync"):
                events = []
                case = f"21233-forward-switch-released-{fault}"

                @contextmanager
                def guard(*args):
                    yield lambda: events.append("verified")
                    events.append("cleanup")
                    if fail == "cleanup":
                        raise OSError("cleanup")

                def sync(fd):
                    events.append("sync")
                    if fail == "sync":
                        raise OSError("sync")

                def sample():
                    events.append("sample")
                    return {"pending": True}

                def publish(name, **fields):
                    events.append(name)
                    if name == "injected":
                        self.assertTrue(fields["product"]["pending"])
                        self.assertEqual(fields["pressure"]["enospc"], fault)

                proc = Mock()
                proc.wait.return_value = 1
                with tempfile.TemporaryDirectory() as tmp, patch.object(c.entry, "RECORDS", Path(tmp)), \
                        patch.object(c.entry, "MARKER", Path(tmp) / "marker"), \
                        patch.object(c.entry, "inputs", return_value=(NEW, "lamp-f3a7")), \
                        patch.object(c.entry, "check_scope"), patch.object(c.subprocess, "run"), \
                        patch.object(c, "child", return_value=nullcontext((proc, 1))), \
                        patch.object(c, "stop_at"), patch.object(c, "changes", return_value=[]), \
                        patch.object(c, "pressure", return_value={"enospc": fault}), \
                        patch.object(c, "product", sample), patch.object(c, "event", publish), \
                        patch.object(faults, "inject", guard), patch.object(c.os, "fsync", sync):
                    (Path(tmp) / "pai-cut-case").write_text(f"{case} {NONCE} {PIN}")
                    (Path(tmp) / c.STATE).write_text(json.dumps({"installed": OLD}))
                    with self.assertRaisesRegex(OSError, fail) if fail else nullcontext():
                        c.attempt(case, PIN, NONCE)
                expected = ["boundary", "verified", "sample", "cleanup", "sync", "injected"]
                self.assertEqual(events, expected[:expected.index(fail) + 1] if fail else expected)

    def test_held_event_waits_for_cleanup_even_without_a_receipt(self):
        from contextlib import ExitStack, contextmanager, nullcontext
        from unittest.mock import MagicMock, Mock

        for published in (True, False):
            events = []

            @contextmanager
            def pressure():
                yield None
                events.append("cleanup")

            def receipt(pin, prior):
                events.append("receipt")
                return published

            def event(name, **fields):
                events.append(name)
                if name == "held":
                    self.assertIs(fields["receipt_under_pressure"], published)

            proc = Mock()
            proc.wait.return_value = 1
            reserve = MagicMock()
            (reserve / "blocks").stat.return_value.st_blocks = 48 * 2048
            with ExitStack() as stack:
                for module, name, value in [
                    (held, "RESERVE", reserve), (held, "receipt_written", receipt),
                    (held, "fixture", Mock()), (held, "present", Mock(return_value=False)),
                    (held, "add_reminder", Mock()), (held, "reminder_proof", Mock()),
                    (held, "observe", Mock(return_value={})), (held, "evidence", Mock(return_value={})),
                    (held, "fenced", Mock()), (held, "snapshot", Mock(return_value={})),
                    (c, "changes", Mock(return_value=[])), (c, "stop_at", Mock()),
                    (c, "product", Mock(return_value={})), (c, "event", event),
                    (c, "sync_records", lambda: events.append("sync")),
                    (c, "child", Mock(return_value=nullcontext((proc, 1)))),
                    (c.entry, "committed", Mock(return_value=OLD)), (faults, "inodes", pressure),
                    (subprocess, "run", Mock()), (c.os.path, "lexists", Mock(return_value=False)),
                    (c.os, "statvfs", Mock(return_value=Mock(f_ffree=0, f_bavail=1))),
                ]:
                    stack.enter_context(patch.object(module, name, value))
                held.attempt([], (PIN, OLD, NEW), NEW, dict(nonce=NONCE), "inodes")
            self.assertEqual(events, ["boundary", "receipt", "cleanup", "sync", "held"])

    def test_incomplete_pressure_blocks_only_terminal_publication(self):
        from contextlib import nullcontext
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            active = root / c.ACTIVE
            held = root / "migration-held.json"
            undone = root / c.UNDONE
            with patch.object(c.entry, "RECORDS", root), patch.object(faults, "Path", return_value=root), \
                    patch.object(c.entry, "synthetic", return_value="lamp-f3a7"):
                for fault, injector in [("full", "full"), ("inodes", "inodes")]:
                    with patch.object(faults, injector, return_value=nullcontext(lambda: None)):
                        with faults.inject(fault, "incomplete", "old-state", 21657) as verify:
                            active.write_text("{}")
                            for destination in [undone, held]:
                                self.assertTrue(destination.is_dir())
                                with self.assertRaises(OSError):
                                    active.replace(destination)
                            with self.assertRaisesRegex(ValueError, "missed outcome"):
                                verify()
                            active.write_text(json.dumps(dict(failure="cannot persist migration outcome",
                                                              automatic_retry=False, isolating=False)))
                            verify()
                        self.assertFalse(held.exists() or undone.exists())
                        active.replace(undone)
                        undone.unlink()
                held.write_text("prior")
                with self.assertRaises(FileExistsError):
                    with faults.inject("full", "incomplete", "old-state", 21657):
                        self.fail("existing decision overwritten")
                self.assertEqual(held.read_text(), "prior")
                self.assertFalse(undone.exists())

    def test_incomplete_undo_requires_pending_legacy_before_reboot(self):
        case = "21233-incomplete-old-state-full"

        def run(args, **kwargs):
            _, stage, name, pin, nonce, _ = args
            self.assertEqual(stage, "cut")
            fields = matrix.key(name, pin, nonce)
            records = [dict(event="boundary", sequence=21609),
                       dict(event="injected", sequence=21609, status=1, product=sample,
                            pressure=dict(enospc="full", blocks=0, inodes=12)),
                       dict(event="host", stage=stage, disk=DISK, offline=True,
                            fresh=True, power_cut=False)]
            data = "".join("PAI-CUT " + json.dumps(dict(item, **fields)) + "\n" for item in records)
            return subprocess.CompletedProcess(args, 0, data.encode())

        for legacy, pending, reason in [("active", False, "incomplete undo"),
                                        ("inactive", True, "one active"),
                                        ("active", True, "missing outcome fault")]:
            sample = dict(legacy=legacy, candidate="inactive", pending=pending)
            with tempfile.TemporaryDirectory() as tmp, patch.object(matrix.subprocess, "run", run):
                path = Path(tmp) / "case"
                with self.assertRaisesRegex(ValueError, reason):
                    matrix.run_row(case, PIN, path, "driver", set())
                self.assertEqual(json.loads((path / "cut.json").read_text())[1]["product"], sample)

    def test_held_no_retry_and_required_evidence(self):
        cases = [name for name, (_, route, _, _) in c.cases() if route == "held"]
        self.assertEqual(len(cases), 12)
        for case in cases:
            fault = dict(c.cases())[case][-1]
            expected = ("cut", "recover") if fault in c.EXHAUSTION else ("cut",)
            self.assertEqual(matrix.stages(case), expected)
            with self.assertRaises(ValueError):
                matrix.seed(Path("unused"), "retry", case, PIN, NONCE)

        def run(args, **kwargs):
            _, stage, name, pin, nonce, _ = args
            self.assertEqual(stage, "cut")
            row = dict(event="held", sequence=21609, status=1, reported=True,
                       parts=dict(voice=True, light=True, expression=True, body=True),
                       stopped=True, preserved=True, forgotten=True, automatic_retry=False,
                       product=dict(legacy="active", candidate="inactive", pending=False))
            if bad in row["parts"]:
                del row["parts"][bad]
            elif bad:
                row[bad] = not row[bad]
            records = [dict(event="boundary", sequence=21609), row,
                       dict(event="host", stage=stage, disk=DISK, offline=True,
                            fresh=True, power_cut=False)]
            data = "".join("PAI-CUT " + json.dumps(dict(item, **matrix.key(name, pin, nonce)))
                           + "\n" for item in records)
            return subprocess.CompletedProcess(args, 0, data.encode())

        for bad in ("reported", "stopped", "preserved", "forgotten", "automatic_retry",
                    "voice", "light", "expression", "body", None):
            with tempfile.TemporaryDirectory() as tmp, patch.object(matrix.subprocess, "run", run):
                path = Path(tmp) / "case"
                if bad:
                    with self.assertRaisesRegex(ValueError, "missing live part" if bad in ("voice", "light", "expression", "body") else "missing held"):
                        matrix.run_row(cases[0], PIN, path, "driver", set())
                else:
                    result = matrix.run_row(cases[0], PIN, path, "driver", set())
                    self.assertTrue(result["held"])
                    self.assertFalse(result["retry"])

    def test_live_parts_require_advancing_ring_and_all_services(self):
        for missing in ("voice", "light", "expression", "body", "time", "publisher", "pid", None):
            def state(args, **kwargs):
                running = args[2] != f"lamp-{missing}.service"
                pid = 4 if missing == "pid" and called[0] >= 3 else 3
                called[0] += 1
                text = f"ActiveState=active\nSubState=running\nMainPID={pid}" if running else (
                    "ActiveState=inactive\nSubState=dead\nMainPID=0")
                return subprocess.CompletedProcess(args, 0, text)

            called = [0]
            samples = [("ring", 1, 10), ("other" if missing == "publisher" else "ring",
                                         1 if missing == "light" else 2, 10 if missing == "time" else 11)]
            with patch.object(held, "light_sample", side_effect=samples), \
                    patch.object(held.time, "monotonic", side_effect=[0, 1, 4]), \
                    patch.object(held.time, "sleep"), patch.object(held.subprocess, "run", state):
                parts = held.live_parts()
                self.assertEqual(all(parts.values()), missing is None)
                if missing in ("time", "publisher"):
                    self.assertFalse(parts["light"])

    def test_idle_voice_still_has_start_intent(self):
        voice = "lamp-voice.service"
        job = dict(baseline=dict(enabled=["lampos.target.wants/" + voice]),
                   running=[voice], before=dict(live=[]))
        held.check_idle_intent(job)
        for change in (dict(running=[]), dict(before=dict(live=[voice])), dict(baseline=dict(enabled=[]))):
            with self.assertRaises(ValueError):
                held.check_idle_intent(dict(job, **change))

    def test_enabled_but_idle_voice(self):
        for enabled, active, pid, ok in ((b"enabled", b"inactive", b"0", True),
                                         (b"disabled", b"inactive", b"0", False),
                                         (b"enabled", b"active", b"0", False),
                                         (b"enabled", b"inactive", b"5", False)):
            with patch.object(faults, "command", side_effect=[
                    enabled, b"ActiveState=" + active + b"\nMainPID=" + pid]):
                if ok:
                    held.idle_voice()
                else:
                    with self.assertRaises(ValueError):
                        held.idle_voice()

    def test_kept_cleanup_no_restore_or_retry(self):
        case = "21233-cleanup-kept-power"
        self.assertEqual(matrix.stages(case), ("cut", "recover"))
        def run(args, **kwargs):
            _, stage, name, pin, nonce, _ = args
            cut = stage == "cut"
            row = dict(event="boundary" if cut else "recover", baseline=21233, sequence=21609,
                       both_agents=True, reserved=bad != "reserve", cleaned=bad != "cleanup",
                       proof=PIN if cut or bad != "write" else DISK,
                       boot=NONCE if cut or bad == "boot" else "b"*32,
                       product=dict(legacy="inactive", candidate="active", pending=bad == "pending"))
            host = dict(event="host", stage=stage, fresh=True, power_cut=cut, disk=DISK, offline=True)
            data = "".join("PAI-CUT " + json.dumps(dict(item, **matrix.key(name, pin, nonce)))
                           + "\n" for item in (row, host))
            return subprocess.CompletedProcess(args, 0, data.encode())

        for bad in ("reserve", "cleanup", "write", "boot", "pending", None):
            with tempfile.TemporaryDirectory() as tmp, patch.object(matrix.subprocess, "run", run):
                path = Path(tmp) / "case"
                if bad:
                    with self.assertRaises(ValueError):
                        matrix.run_row(case, PIN, path, "driver", set())
                else:
                    result = matrix.run_row(case, PIN, path, "driver", set())
                    self.assertTrue(result["kept"])
                    self.assertFalse(result["retry"])

    def test_cleanup_observer_rejects_undo(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(c.entry, "RECORDS", Path(tmp)), \
                patch.object(held, "RESERVE", Path(tmp) / "reserve"), \
                patch.object(held, "kept_proof", return_value={}), patch.object(c.entry, "restore") as undo:
            (Path(tmp) / c.KEPT).touch()
            with self.assertRaises(ValueError):
                held.before_cleanup(PIN, NONCE, 1)
            self.assertTrue(held.after_cleanup(PIN, NONCE)["cleaned"])
            for name in (c.ACTIVE, c.UNDONE, held.HELD.name):
                marker = Path(tmp) / name
                marker.touch()
                with self.assertRaises(ValueError):
                    held.after_cleanup(PIN, NONCE)
                marker.unlink()
            undo.assert_not_called()

    def test_light_colour_and_level(self):
        header = dict(topic="light/state", source="ring", kind="latest", enc="json",
                      seq=1, boot="publisher", at_unix_ms=1000, at_us=33,
                      type="lamp_msgs/Light", expires_ms=3000)
        with tempfile.TemporaryDirectory() as tmp, patch.object(held.time, "time_ns", return_value=2000000000):
            path = Path(tmp) / "latest"
            with patch.object(held, "Path", return_value=path):
                for colour, level in (("bogus", 1), ("warm", 0), ("red", 6), ("red", True)):
                    with self.subTest(colour=colour, level=level):
                        state = dict(on=True, colour=colour, level=level)
                        path.write_text(json.dumps(header) + "\n" + json.dumps(state))
                        with self.assertRaisesRegex(ValueError, "invalid ring sample"):
                            held.light_sample()
                path.write_text(json.dumps(header) + "\n" + json.dumps(dict(on=False, colour="blue", level=5)))
                self.assertEqual(held.light_sample(), ("publisher", 1, 33))

    def test_light_sample_off_is_valid_but_stale_is_not(self):
        header = dict(topic="light/state", source="ring", kind="latest", enc="json",
                      seq=1, boot="publisher", at_unix_ms=1000, at_us=33,
                      type="lamp_msgs/Light", expires_ms=3000)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "latest"
            path.write_text(json.dumps(header) + "\n" + json.dumps(dict(on=False, colour="warm", level=1)))
            with patch.object(held, "Path", return_value=path), \
                    patch.object(held.time, "time_ns", side_effect=[2000000000, 4001000000]):
                self.assertEqual(held.light_sample(), ("publisher", 1, 33))
                with self.assertRaises(ValueError):
                    held.light_sample()

    def test_fault_requires_fence_quiet_journal_and_stopped_writers(self):
        with patch.object(held, "Path") as path, patch.object(c, "changes") as changes, patch.object(
                held.subprocess, "run", return_value=subprocess.CompletedProcess([], 3, b"inactive")) as run:
            path.return_value.is_file.return_value = False
            changes.return_value = []
            with self.assertRaises(ValueError):
                held.fenced(8)
            path.return_value.is_file.return_value = True
            changes.return_value = [c.DATA]
            with self.assertRaises(ValueError):
                held.fenced(8)
            changes.return_value = []
            held.fenced(8)
            self.assertEqual(run.call_count, 2)
            run.return_value = subprocess.CompletedProcess([], 0, b"active")
            with self.assertRaises(ValueError):
                held.fenced(8)

    def test_held_fixture_and_byte_drift(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            with held.closing(held.sqlite3.connect(root / held.DB)) as db:
                db.execute("create table people(person text primary key)")
            held.fixture(root, "synthetic", True)
            self.assertTrue(held.present(root, "synthetic", tmp))
            before = held.snapshot(root)
            held.fixture(root, "synthetic", False)
            self.assertFalse(held.present(root, "synthetic", tmp))
            self.assertNotEqual(before, held.snapshot(root))
            with self.assertRaises(ValueError):
                held.fixture(root, "synthetic", False)

    def test_held_requires_health_and_stopped_writers(self):
        receipt = dict(failure="failure", automatic_retry=False, held_units=[held.UNIT])
        stopped = subprocess.CompletedProcess([], 3, b"inactive")
        active = subprocess.CompletedProcess([], 0, b"active")
        for bad in (None, "receipt", "health", "old", "new"):
            report = dict(receipt, status="held", automatic_retry=bad == "health")
            health = subprocess.CompletedProcess([], 1, json.dumps(report).encode())
            replies = [health, active if bad == "old" else stopped, active if bad == "new" else stopped]
            with patch.object(held.guest, "read", return_value=dict(receipt, failure="" if bad == "receipt" else "x")), \
                    patch.object(held.os.path, "lexists", return_value=False), \
                    patch.object(held.subprocess, "run", side_effect=replies):
                if bad:
                    with self.assertRaises(ValueError):
                        held.reported()
                else:
                    held.reported()

    def test_verified_seals_pin_and_prior(self):
        def classify(name, obj, back=False):
            return c.classify(name, obj, PIN, OLD, NEW, back)
        data = dict(version=2, moves=dict(absent=[], aliases={}, parents={}, links=dict(entries=[])), phase="Verified", sequence=21609, graph=None)
        self.assertEqual(classify(c.DATA, data), "verified")
        with self.assertRaises(ValueError):
            classify(c.DATA, dict(data, accounts=PIN))
        data["graph"] = PIN
        self.assertEqual(classify(c.DATA, data), "pinned")
        self.assertEqual(classify(c.DATA, dict(data, accounts=PIN)), "accounts")
        for bad in (dict(data, sequence=17), dict(data, graph="x")):
            with self.assertRaises(ValueError):
                classify(c.DATA, bad)
        job = dict(phase="Switch", skill_scratch_owned=True, release="release", old=dict(installed=OLD))
        self.assertEqual(classify(c.ACTIVE, job), "switch-owned")
        self.assertEqual(classify(c.ACTIVE, job, True), "reacquired")
        job["skill_scratch_owned"] = False
        self.assertEqual(classify(c.ACTIVE, job), "switch-released")
        self.assertEqual(classify(c.ACTIVE, job, True), "republished")
        self.assertEqual(classify(c.KEPT, job), "kept")
        self.assertEqual(classify(c.UNDONE, job), "outcome")
        self.assertEqual(classify(c.STATE, dict(installed=NEW, previous=OLD)), "new-state")
        with self.assertRaises(ValueError):
            classify(c.ACTIVE, dict(job, release="another"))
        with self.assertRaises(ValueError):
            classify(c.STATE, dict(installed=NEW, previous=NEW))

    @staticmethod
    def watch_event(name, mask):
        data = name.encode() + bytes(1)
        return struct.pack("=iIII", 1, mask, 0, len(data)) + data

    def test_reserve_reclaim_is_distinct_from_success_cleanup(self):
        release = self.watch_event(".migration-reserve", 0x40000200)
        decision = self.watch_event(c.UNDONE, 0x80)
        noise = self.watch_event(c.DATA, 0x80) + self.watch_event(".migration-reserve", 0x200) + self.watch_event(c.UNDONE, 0x40000080)
        for first, last, expected in [(release, decision, ["release", "reversed"]),
                                      (decision, release, ["reversed", "release"])]:
            with patch.object(c.os, "read", side_effect=[first, noise + last, BlockingIOError()]):
                self.assertEqual(c.changes(1, outcomes=True), expected)
        with self.assertRaises(ValueError):
            c.moved(release)
        with self.assertRaises(ValueError):
            c.moved(struct.pack("=iIII", -1, 0x4000, 0, 0), outcomes=True)

    def test_reserve_release_alone_cannot_identify_a_published_hold(self):
        release = self.watch_event(".migration-reserve", 0x40000200)
        terminal = self.watch_event("migration-held.json", 0x80)
        self.assertEqual(c.moved(release, outcomes=True), ["release"])
        self.assertEqual(c.moved(release + terminal, outcomes=True), ["release", "held"])
        self.assertEqual(c.moved(terminal), [])
        for mask in (0x40000080, 0x200, 0x40000200):
            self.assertEqual(c.moved(self.watch_event("migration-held.json", mask), outcomes=True), [])

    def test_reclaimed_success_is_saved_but_does_not_pass_the_failure_gate(self):
        case = "21233-abort-old-state-inodes"
        order = ["release", "reversed"]

        def run(args, **kwargs):
            _, stage, name, pin, nonce, _ = args
            self.assertEqual(stage, "cut")
            fields = matrix.key(name, pin, nonce)
            rows = [dict(event="boundary", sequence=21660),
                    dict(event="injected", sequence=21660, status=0, outcome_order=order,
                         product=dict(legacy="active", candidate="inactive", pending=False),
                         pressure=dict(enospc="inodes", blocks=12, inodes=0)),
                    dict(event="host", stage="cut", disk=DISK, offline=True, fresh=True, power_cut=False)]
            data = "".join("PAI-CUT " + json.dumps(dict(item, **fields)) + "\n" for item in rows)
            return subprocess.CompletedProcess(args, 0, data.encode())

        with tempfile.TemporaryDirectory() as tmp, patch.object(matrix.subprocess, "run", run):
            path = Path(tmp) / case
            with self.assertRaisesRegex(ValueError, "no job failure"):
                matrix.run_row(case, PIN, path, "driver", set())
            self.assertEqual(c.entry.read(path / "cut.json")[1]["outcome_order"], order)

    def test_forward_observer_allows_full_quiet_wait_before_parking(self):
        from unittest.mock import Mock
        proc = Mock()
        proc.poll.return_value = None
        rows = [dict(release="release", old=dict(installed=OLD), phase=phase)
                for phase in ("Programs", "Parking")]
        with tempfile.TemporaryDirectory() as tmp, patch.object(c.entry, "RECORDS", Path(tmp)), \
                patch.object(c.time, "monotonic", side_effect=[0, 100, 3701]), \
                patch.object(c.select, "select", return_value=([1], [], [])), \
                patch.object(c, "changes", side_effect=[[c.ACTIVE], [], []] * 2), \
                patch.object(c.os, "waitpid", return_value=(1, 0)), \
                patch.object(c.os, "WIFSTOPPED", return_value=True), \
                patch.object(c.entry, "read", side_effect=rows):
            c.stop_at(proc, 1, ["programs", "parking"], (PIN, OLD, NEW), False)
        self.assertEqual([call.args[0] for call in proc.send_signal.call_args_list],
                         [c.signal.SIGSTOP, c.signal.SIGCONT, c.signal.SIGSTOP])
        for steps, back, limit in [(["programs"], False, 1800),
                                   (["programs", "parking"], False, 5400),
                                   (["republished"], True, 1800)]:
            with patch.object(c.time, "monotonic", side_effect=[0, limit]), \
                    self.assertRaisesRegex(ValueError, "boundary missed"):
                c.stop_at(proc, 1, steps, (PIN, OLD, NEW), back)

    def test_driver_deadlines_cover_quiet_once_and_bound_recovery(self):
        for route in (*c.ROUTES, "held", "cleanup"):
            self.assertEqual(matrix.stage_timeout("cut", route),
                             7800 if route in ("forward", "cleanup") else 9600)
            self.assertEqual(matrix.stage_timeout("retry", route), 7800)
            for stage in ("recover", "audit"):
                self.assertEqual(matrix.stage_timeout(stage, route), 4200)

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
        for fault in ("full", "inodes", "start", "damaged"):
            with patch.object(c.entry, "synthetic", return_value="other"):
                with self.assertRaises(ValueError):
                    faults.inject(fault, "forward", "graph", 21609)
        with tempfile.TemporaryDirectory() as root, patch.object(faults, "Path", return_value=Path(root)), \
                patch.object(faults, "command", return_value=b"Result=success"):
            with faults.failed_start(False) as verify:
                with self.assertRaises(ValueError):
                    verify()
            self.assertEqual(list(Path(root).iterdir()), [])

    def test_disk_matrix_covers_every_nonterminal_publication_twice(self):
        from types import SimpleNamespace
        rows = dict(c.cases())
        self.assertEqual(len(c.catalog()), 62)
        self.assertNotIn("var/lib/lamp-journal", c.catalog())
        for base in c.BASELINES:
            for fault, blocks, free in [("full", 0, 42), ("inodes", 128, 0)]:
                cases = [case for case, (b, route, _, kind) in rows.items()
                         if b == base and route != "held" and kind == fault]
                self.assertEqual(len(cases), 33)
                for case in cases:
                    self.assertEqual(matrix.stages(case), matrix.STAGES)
                    evidence = c.pressure(fault, SimpleNamespace(f_bavail=blocks, f_ffree=free))
                    matrix.check_pressure(dict(pressure=evidence), fault)
                    for bad in [None, dict(evidence, enospc="other"), dict(evidence, blocks=True),
                                dict(evidence, blocks=0, inodes=0), dict(evidence, blocks=1, inodes=1)]:
                        with self.assertRaises(ValueError):
                            matrix.check_pressure(dict(pressure=bad), fault)
                for b, i in [(1, 1), (0, 0), (free, blocks)]:
                    with self.assertRaises(ValueError):
                        c.pressure(fault, SimpleNamespace(f_bavail=b, f_ffree=i))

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

    def test_disk_rows_check_recovery_audit_and_retry_on_one_clone(self):
        seen = set()
        pending = False

        def run(args, **kwargs):
            _, stage, case, pin, nonce, _ = args
            baseline, route, _, fault = dict(c.cases())[case]
            disk = c.entry.sha(case.encode())
            host = dict(event="host", stage=stage, disk=disk, offline=True, fresh=True,
                        power_cut=False, snapshot=PIN, before_boot=PIN)
            product = dict(legacy="inactive" if stage == "retry" else "active",
                           candidate="active" if stage == "retry" else "inactive",
                           pending=stage == "cut" and route == "incomplete")
            if stage == "retry":
                if pending is None:
                    del product["pending"]
                else:
                    product["pending"] = pending
            rows = [dict(event=stage, baseline=baseline, sequence=21651, product=product,
                         entries=29, tables=34, ok=True, integrity=True)]
            if stage == "cut":
                evidence = dict(enospc=fault, blocks=0 if fault == "full" else 120,
                                inodes=0 if fault == "inodes" else 32)
                rows[0].update(event="injected", status=1, pressure=evidence)
                if route == "incomplete":
                    rows[0]["outcome_blocked"] = True
                rows.insert(0, dict(event="boundary", sequence=21651))
            data = "".join("PAI-CUT " + json.dumps(dict(item, **matrix.key(case, pin, nonce)))
                           + "\n" for item in [*rows, host])
            return subprocess.CompletedProcess(args, 0, data.encode())

        with tempfile.TemporaryDirectory() as tmp, patch.object(matrix.subprocess, "run", run), \
                patch.object(matrix, "seed"):
            for name, (_, route, _, fault) in c.cases():
                if route != "held" and fault in ("full", "inodes"):
                    result = matrix.run_row(name, PIN, Path(tmp) / name, "driver", seen)
                    self.assertTrue(result["ok"] and result["retry"])
            self.assertEqual(len(seen), 132)
            for pending in (True, None, 0):
                with self.assertRaisesRegex(ValueError, "unfinished retry"):
                    matrix.run_row("21233-forward-moving-inodes", PIN, Path(tmp) / str(pending),
                                   "driver", set())

    def test_replay_wrong_disk_or_missing_power_proof_refused(self):
        fields = matrix.key(CASE, PIN, NONCE)
        with self.assertRaises(ValueError):
            matrix.events(b"PAI-CUT {}", fields, ["boundary"])
        with self.assertRaises(ValueError):
            matrix.events(b"", fields, ["boundary"])
        for changed in ("agents", "disk", "snapshot", "power", "dark", "both", "drift", "none"):
            def run(args, **kwargs):
                _, stage, case, pin, nonce, _ = args
                host = dict(event="host", stage=stage, disk=DISK, offline=True,
                            fresh=True, power_cut=changed != "power", snapshot=PIN, before_boot=PIN)
                if changed == "disk" and stage == "recover":
                    host["disk"] = "d" * 64
                if changed == "snapshot" and stage == "retry":
                    host["before_boot"] = DISK
                row = dict(event="boundary" if stage == "cut" else stage,
                           sequence=21609, both_agents=changed != "agents", baseline=21233, entries=22, integrity=True,
                           tables=34, ok=stage != "audit" or changed != "drift")
                row["product"] = dict(
                    legacy="inactive" if stage == "retry" or changed == "dark" else "active",
                    candidate="active" if stage == "retry" or changed == "both" else "inactive",
                    pending=False)
                data = "".join("PAI-CUT " + json.dumps(dict(item, **matrix.key(case, pin, nonce)))
                               + "\n" for item in (row, host))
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
for phase in ['Programs', 'Parking']:
    stage = root / 'stage'
    stage.write_text(json.dumps(dict(phase=phase, old=dict(installed=json.loads(sys.argv[2])), release='release')))
    os.replace(stage, root / 'migration-active.json')
    time.sleep(0.5)
""", tmp, json.dumps(OLD)]
        with c.child(command) as (proc, fd):
            c.stop_at(proc, fd, ["programs", "parking"], (PIN, OLD, NEW), False)
            proc.send_signal(c.signal.SIGCONT)
            assert proc.wait(timeout=5) == 0


if sys.platform == "linux":
    Cuts.test_linux_publication = staticmethod(linux_publication_probe)


if __name__ == "__main__":
    unittest.main()
