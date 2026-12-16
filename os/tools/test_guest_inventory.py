"""Synthetic inventory tests. No VM or real device."""
import contextlib
import io
import json
import os
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch

import guest_inventory as inv


class Inventory(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.work = Path(tmp.name).resolve()
        self.root = self.work / "root"
        self.db = self.root / inv.MEMORY
        self.db.parent.mkdir(parents=True)
        (self.root / "etc").mkdir()
        (self.root / "etc/hostname").write_text("lamp-f3a7")
        self.state = self.root / inv.STATE
        self.state.parent.mkdir()
        self.baseline = self.work / "receipt"
        self.state.write_text('{"installed":{"sequence":21233}}')
        self.sql("""
          create table entries(id integer primary key, value);
          insert into entries values(1,'private');
          create virtual table search using fts5(body);
          insert into search values('private');
        """)
        if not hasattr(os, "listxattr"):
            for name, value in [("listxattr", []), ("getxattr", b"")]:
                stub = patch.object(os, name, create=True, return_value=value)
                stub.start()
                self.addCleanup(stub.stop)
        readonly = patch.object(os, "statvfs")
        readonly.start().return_value.f_flag = os.ST_RDONLY
        self.addCleanup(readonly.stop)

    def sql(self, script):
        with contextlib.closing(sqlite3.connect(self.db)) as conn:
            conn.executescript(script)

    def test_both_baselines_and_no_receipt_overwrite(self):
        for number in (21233, 21434):
            self.state.write_text(json.dumps(dict(installed=dict(sequence=number))))
            baseline = self.work / str(number)
            first = inv.run("capture", self.root, baseline)
            self.assertEqual(first["baseline"], number)
            self.assertEqual(baseline.stat().st_mode & 0o777, 0o600)
            self.assertTrue(inv.run("compare", self.root, baseline)["ok"])
            with self.assertRaises(FileExistsError):
                inv.run("capture", self.root, baseline)

    def test_page_layout_drift_keeps_metadata_strict(self):
        inv.run("capture", self.root, self.baseline)
        self.sql("VACUUM;")
        result = inv.run("compare", self.root, self.baseline)
        self.assertTrue(result["memory_bytes_changed"])
        self.assertTrue(result["ok"])
        self.db.chmod(self.db.stat().st_mode ^ 0o100)
        self.assertFalse(inv.run("compare", self.root, self.baseline)["ok"])

    def test_extra_parent_modes_hardlinks_symlink_and_special_files(self):
        file = self.root / "original"
        file.write_bytes(b"same")
        twin = self.root / "twin"
        os.link(file, twin)
        link = self.root / "link"
        link.symlink_to("/no/such/outside/file")
        os.mkfifo(self.root / "pipe")
        inv.run("capture", self.root, self.baseline)
        (self.root / "opt/pai").mkdir(parents=True)
        twin.unlink()
        twin.write_bytes(b"same")
        link.unlink()
        link.symlink_to("../../outside")
        self.state.chmod(0o400)
        (self.root / "pipe").unlink()
        report = self.work / "report"
        result = inv.run("compare", self.root, self.baseline, report)
        self.assertFalse(result["ok"])
        self.assertEqual(result["differences"], dict(added=2, changed=4, removed=1))
        self.assertEqual(json.loads(report.read_bytes())["changes"]["opt/pai"], "added")
        self.assertEqual(report.stat().st_mode & 0o777, 0o600)

    def test_wal_is_included_and_source_is_untouched(self):
        inv.run("capture", self.root, self.baseline)
        with contextlib.closing(sqlite3.connect(self.db)) as db:
            db.execute("PRAGMA journal_mode=WAL")
            db.execute("UPDATE entries SET value='different'")
            db.commit()
            snapshot = {p: p.read_bytes() for p in self.db.parent.iterdir()}
            diff = inv.run("compare", self.root, self.baseline)
            self.assertFalse(diff["ok"])
            self.assertEqual(diff["differing_tables"], 1)
            self.assertFalse(diff["search_data_only"])
            self.assertEqual(snapshot, {p: p.read_bytes() for p in self.db.parent.iterdir()})

    def test_bad_store_and_foreign_sidecar_refuse_without_path_disclosure(self):
        out = io.StringIO()
        side = Path(str(self.db) + "-wal")
        side.symlink_to(self.state)
        with self.assertRaises(ValueError):
            inv.run("capture", self.root, self.baseline)
        side.unlink()
        self.db.write_bytes(b"unreadable private data")
        with patch("sys.argv", ["inventory", "capture", str(self.root), str(self.baseline)]), \
                contextlib.redirect_stdout(out):
            self.assertEqual(inv.main(), 2)
        self.assertNotIn("private", out.getvalue())
        self.assertNotIn(str(self.root), out.getvalue())
        self.assertFalse(self.baseline.exists())

    def test_xattrs_and_typed_values_count(self):
        inv.run("capture", self.root, self.baseline)
        with patch.object(inv, "attributes", return_value={"user.name": "changed"}):
            self.assertFalse(inv.run("compare", self.root, self.baseline)["ok"])
        self.assertNotEqual(inv.table([(b"1",)]), inv.table([("1",)]))
        self.assertNotEqual(inv.table([(1,)]), inv.table([(1.0,)]))
        self.assertNotEqual(inv.table([(None,)]), inv.table([("",)]))

    def test_search_index_maintenance_is_visible_even_when_rows_match(self):
        # Force FTS segments to merge without changing any visible text.
        for i in range(5):
            self.sql(f"insert into search values('row {i}')")
        inv.run("capture", self.root, self.baseline)
        self.sql("insert into search(search) values('optimize')")
        diff = inv.run("compare", self.root, self.baseline, self.work / "diff")
        self.assertFalse(diff["ok"])
        report = json.loads((self.work / "diff").read_bytes())
        self.assertIn("table:search_data", report["differing_tables"])
        self.assertNotIn("table:search", report["differing_tables"])
        self.assertNotIn("table:entries", report["differing_tables"])

    def test_reject_other_guest_and_untracked_hard_links(self):
        host = self.root / "etc/hostname"
        host.write_text("other")
        with self.assertRaises(ValueError):
            inv.run("capture", self.root, self.baseline)
        host.write_text("lamp-f3a7")
        os.link(host, self.work / "untracked")
        with self.assertRaises(ValueError):
            inv.run("capture", self.root, self.baseline)

    def test_writable_mount_or_receipt_in_guest_refused(self):
        with self.assertRaises(ValueError):
            inv.run("capture", self.root, self.root / "receipt")
        os.statvfs.return_value.f_flag = 0
        with self.assertRaises(ValueError):
            inv.run("capture", self.root, self.baseline)


if __name__ == "__main__":
    unittest.main()
