import copy
import json
from pathlib import Path
import shutil
import sqlite3
import stat
import tempfile
import unittest
from unittest import mock

import guest_four_checks as g
import guest_stages as s

REG, EXE, DIR, LNK = (stat.S_IFREG | 0o644, stat.S_IFREG | 0o755, stat.S_IFDIR | 0o755,
                      stat.S_IFLNK | 0o777)
SIGNED, OLD = "a" * 64, "b" * 64
TABLES = {"schema": [1, "s"], "table:entries": [3, "e"], "table:search_data": [4, "d"]}
WANTS = "etc/systemd/system/multi-user.target.wants/"


def entry(content, mode=REG):
    return dict(mode=mode, uid=0, gid=0, attrs={}, content=content)


def mute(muted=True, reason="sleep", clock="c0"):
    return dict(muted=muted, reason=reason, through_us=1, clock=clock)


def session(entries, root, sid):
    entries[root + sid] = entry(None, DIR)
    entries[root + sid + "/metadata"] = entry(None, DIR)
    entries[root + sid + "/metadata/0.log"] = entry(sid)


LEG_S, NEW_S = g.SESSIONS


def parent():
    e = {
        "etc/lampOS": entry(None, DIR), "etc/lampOS/person": entry(None, DIR),
        "etc/lampOS/person/name": entry("p"),
        "var/lib/lampOS/voice/mute/record.json": entry("m"),
        "var/lib/lampos-memory/memory-days.sqlite3": entry("db"),
        "var/lib/lampos-schedule/s.sqlite3": entry("sched"),
        "usr/local/lib/lampos/lamp-update-back": entry(OLD, EXE),
        WANTS + "lamp-voice.service": entry("lv", LNK),
    }
    session(e, LEG_S, "old")
    return dict(version=2, layout="legacy", sequence=21233, entries=e,
                tables=copy.deepcopy(TABLES), mute=dict(legacy=mute(), renamed=None))


def ordinary():
    o = copy.deepcopy(parent())
    session(o["entries"], LEG_S, "ord")
    o["mute"]["legacy"] = mute(clock="c1")
    return o


def first():
    p = parent()
    e = {}
    for name, value in p["entries"].items():
        e[s.renamed(name) or name] = value
    del e[WANTS + "lamp-voice.service"]
    e[WANTS + "pai-voice.service"] = entry("pv", LNK)
    e["opt/pai/voice/current"] = entry("v", EXE)
    e["usr/local/lib/lampos/lamp-update-back"] = entry(SIGNED, EXE)
    session(e, NEW_S, "m1")
    return dict(version=2, layout="renamed", sequence=21915, entries=e,
                tables=dict(TABLES, **{"table:search_data": [4, "d2"]}),
                mute=dict(legacy=None, renamed=mute(clock="c2")))


def returned():
    r = ordinary()
    r["entries"]["usr/local/lib/lampos/lamp-update-back"] = entry(SIGNED, EXE)
    r["entries"]["usr/local/lib/lampos/lamp-update-back.prev"] = entry(OLD, EXE)
    session(r["entries"], LEG_S, "m1")  # the first migration's start, moved back
    session(r["entries"], LEG_S, "r1")
    r["mute"]["legacy"] = mute(clock="c3")
    return r


def second():
    x = first()
    session(x["entries"], NEW_S, "r1")
    session(x["entries"], NEW_S, "m2")
    x["entries"]["var/lib/lamp-journal/2"] = entry("j")
    x["mute"]["renamed"] = mute(clock="c4")
    return x


class Stages(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.dir)

    def run_compare(self, edit=None):
        caps = dict(parent=parent(), ordinary=ordinary(), first=first(), returned=returned(),
                    second=second())
        if edit:
            edit(caps)
        paths = []
        for name, data in caps.items():
            path = self.dir / name
            if path.exists():
                path.unlink()
            g.save(path, data)
            paths.append(path)
        private = self.dir / "private"
        if private.exists():
            private.unlink()
        result = s.compare("21915", *paths, SIGNED, private)
        self.assertEqual(stat.S_IMODE(private.stat().st_mode), 0o600)
        return result, json.loads(private.read_bytes())["rows"]

    def test_full_path_passes(self):
        result, rows = self.run_compare()
        self.assertTrue(result["ok"], json.dumps(result, indent=1))
        self.assertEqual(result["verify"]["counts"], {"preserved": 6})
        self.assertEqual(result["again"]["activation_links"],
                         dict(first=1, second=1, only_first=0, only_second=0))
        self.assertEqual(result["again"]["additions"]["voice_starts"], 2)
        self.assertEqual(rows, [])
        self.assertNotIn("person", json.dumps(result))

    def test_verify_catches_a_lost_or_changed_store_entry_and_a_lost_mute(self):
        def lost(c):
            del c["first"]["entries"]["etc/pai/person/name"]
            del c["second"]["entries"]["etc/pai/person/name"]

        def changed(c):
            c["first"]["entries"]["var/lib/pai-schedule/s.sqlite3"] = entry("other")
            c["second"]["entries"]["var/lib/pai-schedule/s.sqlite3"] = entry("other")

        def unmuted(c):
            c["first"]["mute"]["renamed"] = mute(muted=False, reason=None)
            c["second"]["mute"]["renamed"] = mute(muted=False, reason=None)
        for edit, row in ((lost, ["verify", "missing", "etc/lampOS/person/name"]),
                          (changed, ["verify", "changed", "var/lib/lampos-schedule/s.sqlite3"]),
                          (unmuted, None)):
            result, rows = self.run_compare(edit)
            self.assertEqual(result["blockers"], ["verify"], edit.__name__)
            if row:
                self.assertIn(row, rows)

    def test_verify_memory_beyond_the_index_blocks(self):
        def edit(c):
            for k in ("first", "second"):
                c[k]["tables"]["table:entries"] = [2, "x"]
        result, _ = self.run_compare(edit)
        self.assertEqual(result["verify"]["memory"]["other"], ["table:entries"])
        self.assertIn("verify", result["blockers"])

    def test_return_leftover_blocks_through_the_four_checks(self):
        def edit(c):
            c["returned"]["entries"]["etc/pai/person/name"] = entry("p")
        result, rows = self.run_compare(edit)
        self.assertEqual(result["blockers"], ["returned"])
        self.assertEqual(result["returned"]["blockers"], ["additions"])
        self.assertIn(["return", "people_or_settings", "block", "etc/pai/person/name"], rows)

    def test_return_needs_the_signed_updater(self):
        def edit(c):
            c["returned"]["entries"]["usr/local/lib/lampos/lamp-update-back"] = entry("c" * 64, EXE)
        result, _ = self.run_compare(edit)
        self.assertEqual(result["returned"]["blockers"], ["updater"])

    def test_again_catches_each_difference(self):
        def lost(c):
            del c["second"]["entries"]["etc/pai/person/name"]

        def link(c):
            c["second"]["entries"][WANTS + "pai-voice.service"] = entry("other", LNK)

        def program(c):
            c["second"]["entries"]["opt/pai/voice/current"] = entry("w", EXE)

        def unmuted(c):
            c["second"]["mute"]["renamed"] = mute(muted=False, reason=None)

        def table(c):
            c["second"]["tables"]["table:entries"] = [9, "z"]

        def leftover(c):
            c["second"]["entries"]["etc/lampOS/person/name"] = entry("p")
        for edit in (lost, link, program, unmuted, table, leftover):
            result, _ = self.run_compare(edit)
            self.assertEqual(result["blockers"], ["again"], edit.__name__)

    def test_again_sessions_need_proof_that_every_boot_writes_one(self):
        def edit(c):
            c["ordinary"] = copy.deepcopy(c["parent"])
            c["ordinary"]["mute"]["legacy"] = mute(clock="c1")
            # Without an ordinary-boot session the return's own starts block too.
        result, _ = self.run_compare(edit)
        self.assertIn("again", result["blockers"])
        self.assertFalse(result["again"]["additions"]["clear"])

    def test_inputs_must_be_the_right_layouts_and_sequences(self):
        for edit in (lambda c: c["first"].update(layout="legacy"),
                     lambda c: c["returned"].update(sequence=21915),
                     lambda c: c["second"].update(sequence=21916),
                     lambda c: c["parent"].update(version=1)):
            with self.assertRaises(ValueError):
                self.run_compare(edit)

    def test_store_names_map_longest_first(self):
        self.assertEqual(s.renamed("etc/lampOS/setup/voice"), "etc/pai/setup/voice")
        self.assertEqual(s.renamed("var/lib/lampos-hermes.old/x"), "var/lib/pai-hermes.old/x")
        self.assertEqual(s.renamed("var/lib/lampos-hermes/x"), "var/lib/pai-hermes/x")
        self.assertIsNone(s.renamed("var/lib/lampos-update/state.json"))
        self.assertIsNone(s.renamed("etc/lampOS/other.toml"))


class Capture(unittest.TestCase):
    def make(self, layout, sequence=17946, mute_record=True):
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        db = root / s.MEMORY[layout]
        db.parent.mkdir(parents=True)
        with sqlite3.connect(db) as con:
            con.execute("CREATE TABLE entries(rid INTEGER PRIMARY KEY, body TEXT)")
            con.execute("CREATE VIRTUAL TABLE search USING fts5(body)")
        con.close()
        state = root / s.STATE
        state.parent.mkdir(parents=True)
        state.write_text(json.dumps({"installed": {"sequence": sequence}}))
        if mute_record:
            rec = root / g.MUTE[layout]
            rec.parent.mkdir(parents=True)
            rec.write_text(json.dumps(dict(version=1, clock_id="k", muted=True, through_us=3)))
        return root

    def capture(self, root):
        out = Path(tempfile.mkdtemp()) / "cap"
        self.addCleanup(shutil.rmtree, out.parent)
        with mock.patch.object(g, "read_only", return_value=True), \
                mock.patch.object(s.inv, "attributes", return_value={}):
            return s.capture(root, out), json.loads(out.read_bytes())

    def test_any_start_and_both_layouts(self):
        for layout, sequence in (("legacy", 17946), ("legacy", 20508), ("renamed", 21915)):
            summary, data = self.capture(self.make(layout, sequence))
            self.assertEqual((summary["layout"], data["sequence"]), (layout, sequence))
            self.assertTrue(data["mute"][layout]["muted"])
            self.assertIn("table:search_data", data["tables"])
            self.assertNotIn(".", data["entries"])

    def test_both_or_no_memory_database_is_refused(self):
        root = self.make("legacy")
        (root / s.MEMORY["renamed"]).parent.mkdir(parents=True)
        (root / s.MEMORY["renamed"]).write_bytes(b"")
        with self.assertRaises(ValueError):
            self.capture(root)

    def test_requires_read_only_mount(self):
        root = self.make("legacy")
        with self.assertRaises(ValueError):
            s.capture(root, root.parent / "x")


if __name__ == "__main__":
    unittest.main()
