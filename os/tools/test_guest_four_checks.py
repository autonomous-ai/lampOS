import contextlib
import copy
import hashlib
import io
import json
import os
import shutil
from pathlib import Path
import stat
import sys
import tempfile
import unittest
from unittest import mock

import guest_four_checks as g

REG = stat.S_IFREG | 0o644
EXE = stat.S_IFREG | 0o755
DIR = stat.S_IFDIR | 0o755
SIGNED = "a" * 64
OLD_EXE = "b" * 64


def entry(content, mode=REG, uid=0, gid=0):
    return dict(mode=mode, uid=uid, gid=gid, attrs={}, content=content)


def record(muted=True, reason="sleep", clock="boot-1", through=10):
    obj = dict(version=1, clock_id=clock, muted=muted, through_us=through)
    if reason is not None:
        obj["reason"] = reason
    return obj


TABLES = {"schema": [1, "s"], "table:entries": [3, "e"], "table:search": [3, "t"],
          "table:search_data": [4, "d"], "table:search_idx": [2, "i"]}


def parent():
    return dict(version=1, baseline=21233, tables=copy.deepcopy(TABLES), entries={
        "etc/hostname": entry("h"),
        "var/lib/lampOS/voice/mute/record.json": entry("m0"),
        "var/lib/lampos-memory/memory-days.sqlite3": entry("db0"),
        "usr/local/lib/lampos/lamp-update-back": entry(OLD_EXE, EXE),
        "var/log/journal/x": entry("l0"),
        "etc/lampOS/person/name": entry("p"),
    })


def report(base, edit=lambda after: None):
    after = copy.deepcopy(base)
    edit(after)
    changes = g.delta(base["entries"], after["entries"])
    tables = sorted(k for k in base["tables"].keys() | after["tables"].keys()
                    if base["tables"].get(k) != after["tables"].get(k))
    return dict(changes=changes, differing_tables=tables, after=after)


def ordinary_boot(after):
    after["entries"]["var/lib/lampOS/voice/mute/record.json"] = entry("m1")
    after["entries"]["var/log/journal/boot"] = entry("l1")
    after["tables"]["table:search_data"] = [4, "d2"]


def kept_cut(after):
    ordinary_boot(after)
    after["entries"]["usr/local/lib/lampos/lamp-update-back"] = entry(SIGNED, EXE)
    after["entries"]["usr/local/lib/lampos/lamp-update-back.prev"] = entry(OLD_EXE, EXE)
    after["entries"]["var/lib/lampos-update/journal/7"] = entry("j")
    after["entries"]["var/lib/lampos-tasks/.harness/cli/data/c"] = entry("c")
    after["entries"]["var/lib/lampos-tasks/.harness/runtime/r"] = entry("r")
    after["entries"]["opt/pai/21915/bin/pai"] = entry("n")
    after["entries"]["var/cache/x"] = entry("x")
    after["entries"]["etc/systemd/system/.lampos-units-21915/lamp-voice.service"] = entry("u")


class Files:
    def __init__(self, test):
        self.dir = Path(tempfile.mkdtemp())
        test.addCleanup(shutil.rmtree, self.dir)

    def put(self, name, obj):
        path = self.dir / name
        g.save(path, obj)
        return path


def mutes(parent_record, cut_record, renamed=None):
    return (dict(version=1, records=dict(legacy=parent_record, renamed=None)),
            dict(version=1, records=dict(legacy=cut_record, renamed=renamed)))


def fields(obj):
    return dict(muted=obj["muted"], reason=obj.get("reason"), through_us=obj["through_us"],
                clock=hashlib.sha256(obj["clock_id"].encode()).hexdigest())


class FourChecks(unittest.TestCase):
    def run_check(self, cut_edit, parent_mute=None, cut_mute=None, renamed=None,
                  updater=SIGNED, base=None, ordinary_edit=ordinary_boot):
        files = Files(self)
        base = base or parent()
        pm, cm = mutes(fields(parent_mute or record()),
                       fields(cut_mute or record(clock="boot-2", through=99)),
                       renamed and fields(renamed))
        args = [files.put("parent", base), files.put("ordinary", report(base, ordinary_edit)),
                files.put("cut", report(base, cut_edit)), files.put("pm", pm),
                files.put("cm", cm)]
        private = files.dir / "private"
        result = g.check("21915", "kept", *args, updater, private)
        named = json.loads(private.read_bytes())
        self.assertEqual(stat.S_IMODE(private.stat().st_mode), 0o600)
        return result, named

    def test_expected_kept_cut_passes_all_four(self):
        result, named = self.run_check(kept_cut)
        self.assertTrue(result["ok"], result)
        self.assertEqual(result["mute"]["counts"], dict(
            clock_rebased=1, flag_equal=1, reason_equal=1, renamed_present=0, watermark_moved=1))
        self.assertEqual(result["updater"]["counts"], dict(prev_is_parent_bytes=1, signed_match=1))
        self.assertEqual(result["memory"]["counts"], dict(index_tables=1, other_tables=0))
        self.assertEqual(result["additions"]["verdicts"], {"pass": 7})
        self.assertEqual(named["additions"], [])

    def test_output_names_no_guest_path(self):
        def cut(after):
            kept_cut(after)
            after["entries"]["etc/lampOS/person/secret-name"] = entry("s")
        result, named = self.run_check(cut)
        text = json.dumps(result)
        self.assertNotIn("secret-name", text)
        self.assertNotIn("etc/lampOS", text)
        self.assertEqual(named["additions"],
                         [["people_or_settings", "block", "etc/lampOS/person/secret-name"]])

    def test_changed_flag_or_reason_blocks(self):
        for cut_mute in (record(muted=False, reason=None), record(reason="other")):
            result, _ = self.run_check(kept_cut, cut_mute=cut_mute)
            self.assertEqual(result["blockers"], ["mute"])

    def test_unmuted_parent_with_rebase_only_passes(self):
        result, _ = self.run_check(
            kept_cut, parent_mute=record(muted=False, reason=None),
            cut_mute=record(muted=False, reason=None, clock="c2", through=5))
        self.assertTrue(result["ok"])

    def test_record_removed_blocks_and_fresh_unmuted_record_passes(self):
        files_result = g.check_mute(*mutes(fields(record()), None))
        self.assertFalse(files_result["clear"])
        fresh = g.check_mute(*mutes(None, fields(record(muted=False, reason=None))))
        self.assertTrue(fresh["clear"])
        muted = g.check_mute(*mutes(None, fields(record())))
        self.assertFalse(muted["clear"])

    def test_renamed_record_left_behind_blocks_as_addition(self):
        def cut(after):
            kept_cut(after)
            after["entries"]["var/lib/pai/voice/mute/record.json"] = entry("r")
        result, named = self.run_check(cut, renamed=record())
        self.assertEqual(result["blockers"], ["additions"])
        self.assertEqual(result["mute"]["counts"]["renamed_present"], 1)
        self.assertEqual(named["additions"][0][0], "mute_record")

    def test_updater_must_match_signed_digest_owner_and_mode(self):
        for exe in (entry("c" * 64, EXE), entry(SIGNED, REG), entry(SIGNED, EXE, uid=1000)):
            def cut(after, exe=exe):
                kept_cut(after)
                after["entries"]["usr/local/lib/lampos/lamp-update-back"] = exe
            result, _ = self.run_check(cut)
            self.assertEqual(result["blockers"], ["updater"], exe)

    def test_prev_must_hold_the_parent_executable(self):
        def cut(after):
            kept_cut(after)
            after["entries"]["usr/local/lib/lampos/lamp-update-back.prev"] = entry(SIGNED, EXE)
        result, _ = self.run_check(cut)
        self.assertEqual(result["updater"]["counts"], dict(prev_other=1, signed_match=1))
        self.assertEqual(result["blockers"], ["updater"])

    def test_other_file_in_updater_chain_blocks(self):
        def cut(after):
            kept_cut(after)
            after["entries"]["usr/local/lib/lampos/lamp-update"] = entry(SIGNED, EXE)
        result, _ = self.run_check(cut)
        self.assertEqual(result["updater"]["counts"]["other_change"], 1)

    def test_unchanged_updater_passes_with_no_comparison(self):
        result, _ = self.run_check(ordinary_boot)
        self.assertEqual(result["updater"], dict(counts={}, clear=True))
        self.assertTrue(result["ok"])

    def test_memory_only_index_tables_pass(self):
        def cut(after):
            kept_cut(after)
            after["tables"]["table:search_idx"] = [2, "i2"]
        result, _ = self.run_check(cut)
        self.assertEqual(result["memory"]["counts"], dict(index_tables=2, other_tables=0))
        for table in ("table:entries", "table:search", "schema"):
            def cut(after, table=table):
                kept_cut(after)
                after["tables"][table] = [9, "z"]
            result, _ = self.run_check(cut)
            self.assertEqual(result["blockers"], ["memory"], table)
            self.assertEqual(result["memory"]["other"], [table])

    def test_addition_classes(self):
        cases = {
            "var/log/pai/x": "pass", "home/u/.cache/a": "pass",
            "var/lib/pai-tasks/.harness/cli/data/a": "pass",
            "var/lib/lampos-tasks/.harness/runtime/a": "pass",
            "var/lib/lampos-tasks/notes/a": "block",
            "var/lib/pai-memory/memory-days.sqlite3-wal": "pass",
            "var/lib/pai-update/round.json": "pass",
            "opt/pai/x": "pass", "usr/local/lib/pai/x": "pass",
            "etc/systemd/system/.lampos-units-21915/x": "pass",
            "etc/systemd/system/.lampos-units-21887/x": "review",
            "var/lib/pai/voice/sessions/a": "block", "var/lib/lampOS/light/a": "block",
            "var/lib/pai-schedule/store/s": "block", "var/lib/private/paiapp-x/a": "block",
            "etc/pai/setup/language": "block", "etc/lampOS/other.toml": "block",
            "etc/pai/sysstat-on": "block", "opt/lampOS/apps/a": "block",
            "etc/systemd/system/multi-user.target.wants/lamp-voice.service": "block",
            "etc/systemd/system/lampos.target.wants/x.service": "block",
            "etc/systemd/system/pai-voice.service": "review",
            "usr/local/bin/lamp": "block", "usr/local/lib/lampos/lamp-x": "pass",
            "var/lib/systemd/random-seed": "review", "root/a": "review",
            "var/lib/lamp-journal/x": "pass", "var/lib/pai-journal/x": "pass",
            "tmp/x": "pass", "var/tmp/x": "pass",
            "var/lib/lampos-tasks/.harness/computer-id": "pass",
            "var/lib/lampos-tasks/harnesses": "pass",
            "var/lib/lampos-tasks/harnesses/pai-tasks/x": "pass",
            "var/lib/lampos-tasks/harnesses/other/x": "block",
            "var/lib/lampOS/voice/sessions/abc": "block",
            "var/lib/lampos-tasks/targets.json": "pass",
            "var/lib/lampos-tasks/targets.json.from-machines": "pass",
            "var/lib/lampos-tasks/notes/targets.json": "block",
            "var/lib/systemd/timers/stamp-pai-x.timer": "review",
        }
        for name, verdict in cases.items():
            self.assertEqual(g.classify(name, "21915")[1], verdict, name)

    def test_voice_start_sessions_pass_when_every_boot_writes_one(self):
        def session(after, sid, files=2):
            root = g.SESSIONS[0] + sid
            after["entries"][root] = entry(None, DIR)
            after["entries"][root + "/metadata"] = entry(None, DIR)
            for i in range(files):
                after["entries"][f"{root}/metadata/{i}.log"] = entry(f"{sid}{i}")

        def ordinary(after):
            ordinary_boot(after)
            session(after, "ord")

        def cut(after):
            ordinary(after)
            kept_cut(after)
            session(after, "s1")
            session(after, "s2", files=5)
        result, named = self.run_check(cut, ordinary_edit=ordinary)
        self.assertTrue(result["ok"], result)
        self.assertEqual(result["additions"]["counts"]["voice_start_session"], 2 + 2 + 7)
        self.assertEqual(result["additions"]["voice_starts"], 2)
        # Without a session in the ordinary boot they stay people's data.
        result, named = self.run_check(cut)
        self.assertEqual(result["blockers"], ["additions"])
        self.assertEqual({row[0] for row in named["additions"]}, {"people_or_settings"})

    def test_session_shapes_outside_metadata_or_reused_ids_block(self):
        def ordinary(after):
            ordinary_boot(after)
            after["entries"][g.SESSIONS[0] + "ord"] = entry(None, DIR)
        base = parent()
        base["entries"][g.SESSIONS[0] + "old"] = entry(None, DIR)
        for extra in ("ord2/audio.wav", "ord2/metadata/deep/x", "old/metadata"):
            def cut(after, extra=extra):
                ordinary(after)
                kept_cut(after)
                after["entries"][g.SESSIONS[0] + "ord2"] = entry(None, DIR)
                after["entries"][g.SESSIONS[0] + "ord2/metadata"] = entry(None, DIR)
                after["entries"][g.SESSIONS[0] + extra] = entry("x")
            result, named = self.run_check(cut, ordinary_edit=ordinary, base=base)
            self.assertEqual(named["additions"],
                             [["people_or_settings", "block", g.SESSIONS[0] + extra]], extra)

    def test_empty_new_state_folders_pass_and_ones_with_files_block(self):
        def cut(after, with_file=False):
            kept_cut(after)
            after["entries"]["var/lib/pai-bridge"] = entry(None, DIR)
            after["entries"]["var/lib/pai-bridge/apps"] = entry(None, DIR)
            after["entries"]["var/lib/pai-npu"] = entry(None, DIR)
            if with_file:
                after["entries"]["var/lib/pai-bridge/apps/a.json"] = entry("a")
        result, _ = self.run_check(cut)
        self.assertTrue(result["ok"], result)
        self.assertEqual(result["additions"]["counts"]["empty_new_state_folder"], 3)
        result, named = self.run_check(lambda after: cut(after, True))
        self.assertEqual(sorted(row[2] for row in named["additions"]),
                         ["var/lib/pai-bridge", "var/lib/pai-bridge/apps",
                          "var/lib/pai-bridge/apps/a.json"])
        self.assertEqual(result["additions"]["counts"]["empty_new_state_folder"], 1)

    def test_empty_legacy_store_folder_passes_only_with_nothing_inside(self):
        def cut(after, inside=None):
            kept_cut(after)
            after["entries"]["var/lib/lampos-bridge"] = entry(None, DIR)
            if inside:
                after["entries"]["var/lib/lampos-bridge/" + inside[0]] = inside[1]
        result, _ = self.run_check(cut)
        self.assertTrue(result["ok"], result)
        self.assertEqual(result["additions"]["counts"]["empty_store_folder"], 1)
        for inside in (("apps", entry(None, DIR)), ("a.json", entry("a"))):
            result, named = self.run_check(lambda after, i=inside: cut(after, i))
            self.assertIn(["people_or_settings", "block", "var/lib/lampos-bridge"],
                          named["additions"], inside)
        # A store folder the parent already had is not one the return made.
        base = parent()
        base["entries"]["var/lib/lampos-bridge"] = entry(None, DIR)
        g_entry = g.boot_written("var/lib/lampos-bridge", base, base, base)
        self.assertIsNone(g_entry)

    def test_new_build_timer_stamp_passes_only_when_empty(self):
        name = "var/lib/systemd/timers/stamp-pai-sysstat.timer"
        for content, ok in ((hashlib.sha256(b"").hexdigest(), True), ("f" * 64, False)):
            def cut(after, content=content):
                kept_cut(after)
                after["entries"][name] = entry(content)
            result, named = self.run_check(cut)
            self.assertEqual(result["ok"], ok, content)
            if not ok:
                self.assertEqual(named["additions"], [["new_build_timer_stamp", "review", name]])
        legacy = "var/lib/systemd/timers/stamp-lamp-x.timer"
        self.assertEqual(g.classify(legacy, "21915"), ("unclassified", "review"))

    def test_additions_are_against_the_ordinary_boot(self):
        def cut(after):
            kept_cut(after)
            after["entries"]["var/lib/systemd/new"] = entry("n")
        result, named = self.run_check(cut)
        # The ordinary boot's own journal addition is not the cut's.
        self.assertEqual(result["additions"]["total"], 8)
        self.assertEqual(result["additions_vs_parent"], 9)
        self.assertEqual(result["blockers"], ["additions"])
        self.assertEqual(named["additions"], [["unclassified", "review", "var/lib/systemd/new"]])

    def test_other_differences_are_reported_but_do_not_decide(self):
        def cut(after):
            kept_cut(after)
            after["entries"]["etc/lampOS/person/name"] = entry("p2")
            del after["entries"]["var/log/journal/x"]
        result, named = self.run_check(cut)
        self.assertTrue(result["ok"])
        self.assertEqual(result["other_differences_vs_ordinary"],
                         {"changed:block": 1, "changed:pass": 1, "removed:pass": 1})
        self.assertIn(["people_or_settings", "changed", "etc/lampOS/person/name"],
                      named["other_differences"])

    def test_inconsistent_report_is_rejected(self):
        files = Files(self)
        base = parent()
        bad = report(base, kept_cut)
        bad["changes"].pop("var/cache/x")
        args = [files.put("parent", base), files.put("ordinary", report(base, ordinary_boot)),
                files.put("cut", bad), *[files.put(n, m) for n, m in
                                         zip(("pm", "cm"), mutes(fields(record()),
                                                                 fields(record())))]]
        with self.assertRaises(ValueError):
            g.check("21915", "kept", *args, SIGNED, files.dir / "private")

    def test_world_readable_evidence_and_bad_digest_are_rejected(self):
        files = Files(self)
        base = parent()
        p = files.put("parent", base)
        rest = [files.put("ordinary", report(base, ordinary_boot)),
                files.put("cut", report(base, kept_cut)),
                *[files.put(n, m) for n, m in zip(("pm", "cm"),
                                                  mutes(fields(record()), fields(record())))]]
        with self.assertRaises(ValueError):
            g.check("21915", "kept", p, *rest, "A" * 64, files.dir / "private")
        os.chmod(p, 0o644)
        with self.assertRaises(ValueError):
            g.check("21915", "kept", p, *rest, SIGNED, files.dir / "private")


class MuteCapture(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.out = Path(tempfile.mkdtemp()) / "mute.json"
        self.addCleanup(shutil.rmtree, self.root)
        self.addCleanup(shutil.rmtree, self.out.parent)

    def write(self, rel, data):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data if isinstance(data, bytes) else json.dumps(data).encode())
        return path

    def capture(self):
        with mock.patch.object(g, "read_only", return_value=True):
            return g.capture_mute(self.root, self.out)

    def test_fields_kept_privately_and_clock_hashed(self):
        self.write(g.MUTE["legacy"], record(clock="secret-clock"))
        self.assertEqual(self.capture(), dict(ok=True, present=["legacy"]))
        saved = json.loads(self.out.read_bytes())
        self.assertEqual(stat.S_IMODE(self.out.stat().st_mode), 0o600)
        self.assertNotIn("secret-clock", self.out.read_text())
        self.assertEqual(saved["records"]["legacy"]["reason"], "sleep")
        self.assertIsNone(saved["records"]["renamed"])

    def test_requires_read_only_mount(self):
        self.write(g.MUTE["legacy"], record())
        with self.assertRaises(ValueError):
            g.capture_mute(self.root, self.out)

    def test_rejects_invalid_records(self):
        bad = [b"not json", record() | {"extra": 1}, record(muted=False, reason="sleep"),
               {k: v for k, v in record().items() if k != "through_us"},
               record() | {"version": 2}, b"{" + b" " * 5000 + b"}"]
        for data in bad:
            self.write(g.MUTE["legacy"], data)
            with self.assertRaises(ValueError, msg=str(data)[:40]):
                self.capture()

    def test_rejects_symlinked_record(self):
        target = self.write("elsewhere.json", record())
        link = self.root / g.MUTE["legacy"]
        link.parent.mkdir(parents=True)
        link.symlink_to(target)
        with self.assertRaises(ValueError):
            self.capture()

    def test_refuses_to_replace_output(self):
        self.write(g.MUTE["legacy"], record())
        self.capture()
        with self.assertRaises(FileExistsError):
            self.capture()

    def test_cli_prints_no_path_on_failure(self):
        argv = ["guest_four_checks.py", "mute", str(self.root), str(self.out)]
        buf = io.StringIO()
        with mock.patch.object(sys, "argv", argv), contextlib.redirect_stdout(buf):
            self.assertEqual(g.main(), 2)
        self.assertNotIn(str(self.root), buf.getvalue())


if __name__ == "__main__":
    unittest.main()
