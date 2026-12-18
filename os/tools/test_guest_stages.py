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

    def run_compare(self, edit=None, bundle=None):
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
        bundle_path = None
        if bundle is not None:
            bundle_path = self.dir / "bundle"
            bundle_path.write_text(json.dumps(bundle))
        result = s.compare("21915", *paths, SIGNED, private, bundle_path)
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
        for edit, row in ((lost, ["verify", "missing", None, "etc/lampOS/person/name"]),
                          (changed, ["verify", "changed", None,
                                     "var/lib/lampos-schedule/s.sqlite3"]),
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

    def test_verify_explains_translated_settings_product_skills_and_boot_writes(self):
        skill = "var/lib/lampOS/skills/welcome/s.toml"
        tasks = "var/lib/lampos-tasks/tasks.sqlite3"
        robot = "etc/lampOS/robot.toml"
        text = "new skill text"
        new_sha = __import__("hashlib").sha256(text.encode()).hexdigest()
        bundle = dict(format="lampos-skills/1", skills=["welcome"],
                      files=[dict(path="welcome/s.toml", text=text)])

        def edit(c, good=True):
            for k in ("parent", "ordinary", "returned"):
                c[k]["entries"][skill] = entry("old skill")
                c[k]["entries"][tasks] = entry("t0")
                c[k]["entries"][robot] = entry("r0")
                c[k]["settings"] = {"robot.toml": dict(says="r0", forward="r1")}
            c["ordinary"]["entries"][tasks] = entry("t1")
            c["returned"]["entries"][tasks] = entry("t1")
            for k in ("first", "second"):
                c[k]["entries"][s.renamed(skill)] = entry(new_sha if good else "edited")
                c[k]["entries"][s.renamed(tasks)] = entry("t2")
                c[k]["entries"][s.renamed(robot)] = entry("r1-bytes")
                c[k]["settings"] = {"robot.toml": dict(says="r1" if good else "r9",
                                                       forward="r1")}
            c["second"]["entries"][s.renamed(tasks)] = entry("t3")
        result, rows = self.run_compare(edit, bundle)
        self.assertTrue(result["ok"], json.dumps(result, indent=1))
        self.assertEqual(result["verify"]["explained"],
                         {"changes_on_ordinary_boot": 1, "product_skill_from_build": 1,
                          "settings_paths_translated": 1})
        self.assertEqual(result["again"]["stores"]["changes_on_ordinary_boot"], 1)
        self.assertEqual(result["skills_bundle_files"], 1)

        result, rows = self.run_compare(lambda c: edit(c, good=False), bundle)
        self.assertEqual(result["blockers"], ["verify"])
        self.assertEqual(result["verify"]["explained"],
                         {"changes_on_ordinary_boot": 1, "unexplained": 2})
        result, _ = self.run_compare(edit)  # without the bundle the skill stays unexplained
        self.assertEqual(result["verify"]["explained"]["unexplained"], 1)

    def test_again_allows_the_reversal_archive_and_the_identity_seal_only(self):
        seal = "opt/pai/.programs-21915/identity"
        archive = "etc/systemd/system/.lampos-units-21915.reversed-4711"

        def edit(c):
            c["first"]["entries"][seal] = entry("ino1")
            c["second"]["entries"][seal] = entry("ino2")
            c["second"]["entries"][archive] = entry(None, DIR)
            c["second"]["entries"][archive + "/pai-voice.service"] = entry("u")
        result, _ = self.run_compare(edit)
        self.assertTrue(result["ok"], json.dumps(result, indent=1))
        self.assertEqual(result["again"]["programs"], {"identity_seal_rewritten": 1})
        self.assertEqual(result["again"]["additions"]["counts"]["reversed_unit_archive"], 2)
        for bad in (".lampos-units-21915.reversed-x/u", ".lampos-units-21914.reversed-1/u"):
            self.assertNotEqual(g.classify("etc/systemd/system/" + bad, "21915")[0],
                                "reversed_unit_archive")

    def test_bundle_paths_stay_inside_the_skills_folder(self):
        path = self.dir / "b"
        for bad in ("../etc/x", "/etc/x"):
            path.write_text(json.dumps(dict(format="lampos-skills/1", skills=[],
                                            files=[dict(path=bad, text="")])))
            with self.assertRaises(ValueError):
                s.load_bundle(path)

    def test_verify_sees_legacy_settings_outside_the_store_list(self):
        pins = "etc/lampOS/controls/controls-pins.json"

        def written_fresh(c):
            for k in ("parent", "ordinary", "returned"):
                c[k]["entries"][pins] = entry("lamp's own pins")
            for k in ("first", "second"):
                c[k]["entries"]["etc/pai/controls/controls-pins.json"] = entry("build default")

        def dropped(c):
            for k in ("parent", "ordinary", "returned"):
                c[k]["entries"][pins] = entry("lamp's own pins")

        def carried(c):
            written_fresh(c)
            for k in ("first", "second"):
                c[k]["entries"]["etc/pai/controls/controls-pins.json"] = entry("lamp's own pins")
        result, rows = self.run_compare(written_fresh)
        self.assertEqual(result["blockers"], ["verify"])
        self.assertEqual(result["verify"]["outside_stores"], {"changed": 1})
        self.assertIn(["verify-outside", "changed", None, pins], rows)
        result, _ = self.run_compare(dropped)
        self.assertEqual(result["verify"]["outside_stores"], {"not_carried": 1})
        result, _ = self.run_compare(carried)
        self.assertTrue(result["ok"], json.dumps(result, indent=1))
        self.assertEqual(result["verify"]["outside_stores"], {"carried": 1})
        self.assertIsNone(s.outside_target("var/lib/lampos-update/state.json"))
        self.assertIsNone(s.outside_target("etc/lampOS/update/key.pub"))

        def setup_parent(c, mode=0o700):
            for k in ("parent", "ordinary", "returned"):
                c[k]["entries"]["var/lib/lampos-setup"] = entry(None, DIR)
            for k in ("first", "second"):
                c[k]["entries"]["var/lib/pai-setup"] = entry(None, stat.S_IFDIR | mode)
        result, _ = self.run_compare(setup_parent)
        self.assertEqual(result["verify"]["outside_stores"], {"fixed_parent_mode": 1})
        self.assertTrue(result["ok"])
        result, _ = self.run_compare(lambda c: setup_parent(c, 0o777))
        self.assertEqual(result["verify"]["outside_stores"], {"changed": 1})
        self.assertIsNone(s.outside_target("etc/lampOS/person/name"))  # a store: checked above

    def test_respelled_links_translated_files_tasks_cli_and_apt(self):
        link = "var/lib/lampos-hermes/venv/bin/python"
        launcher = "var/lib/lampos-tasks/.local/bin/harness"
        cli = "var/lib/pai-tasks/.harness/cli/data/harness.log"

        def edit(c, same_target=True, translated="t-new"):
            for k in ("parent", "ordinary", "returned"):
                c[k]["entries"][link] = dict(entry("abs", LNK),
                                             resolves="var/lib/lampos-hermes/py/3.14")
                c[k]["entries"][launcher] = dict(entry("t-old"), translated="t-new")
            for k in ("first", "second"):
                c[k]["entries"][s.renamed(link)] = dict(
                    entry("rel", LNK),
                    resolves="var/lib/pai-hermes/py/3.14" if same_target else "usr/bin/py")
                c[k]["entries"][s.renamed(launcher)] = entry(translated)
            c["first"]["entries"][cli] = entry("l1")
            c["second"]["entries"][cli] = entry("l2")
            c["returned"]["entries"]["var/lib/apt/daily_lock"] = entry("")
        result, _ = self.run_compare(edit)
        self.assertTrue(result["ok"], json.dumps(result, indent=1))
        self.assertEqual(result["verify"]["explained"],
                         {"link_respelled_same_target": 1, "paths_translated": 1})
        self.assertEqual(result["again"]["stores"]["tasks_runtime_or_cli"], 1)
        self.assertEqual(g.classify("etc/systemd/system/lamp-update-writer.service", "21929"),
                         ("updater_writer_unit", "pass"))
        self.assertEqual(g.classify("etc/systemd/system/lamp-update-other.service", "21929")[1],
                         "block")
        result, _ = self.run_compare(lambda c: edit(c, False, "other"))
        self.assertEqual(result["verify"]["explained"], {"unexplained": 2})

    def test_a_mute_every_boot_ends_is_held_to_the_ordinary_boot(self):
        def ended(c):
            for k in ("ordinary", "returned"):
                c[k]["mute"]["legacy"] = mute(muted=False)
            for k in ("first", "second"):
                c[k]["mute"]["renamed"] = mute(muted=False)
        result, _ = self.run_compare(ended)
        self.assertTrue(result["ok"], json.dumps(result, indent=1))
        self.assertEqual(result["mute_reference"], "ordinary_boot")

        def lost_only_in_migration(c):
            for k in ("first", "second"):
                c[k]["mute"]["renamed"] = mute(muted=False)
        result, _ = self.run_compare(lost_only_in_migration)
        self.assertEqual(result["mute_reference"], "parent")
        self.assertIn("verify", result["blockers"])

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

    def test_settings_digests_follow_setting_paths_translation(self):
        old = self.make("legacy")
        new = self.make("renamed")
        voice = {"credential_file": "/etc/lampOS/voice/key", "model": "m",
                 "instruction_file": "/home/me/i.txt", "temperature": 0.70}
        (old / "etc/lampOS/voice").mkdir(parents=True)
        (old / "etc/lampOS/voice/provider.json").write_text(json.dumps(voice))
        (old / "etc/lampOS/robot.toml").write_text(
            'name = "/etc/lampOS/keep"\n[controls]\npins = "/etc/lampOS/pins.toml"\n')
        moved = dict(voice, credential_file="/etc/pai/voice/key")
        (new / "etc/pai/voice").mkdir(parents=True)
        (new / "etc/pai/voice/provider.json").write_text(json.dumps(moved, indent=2))
        (new / "etc/pai/robot.toml").write_text(
            'name = "/etc/lampOS/keep"\n\n[controls]\npins = "/etc/pai/pins.toml"\n')
        _, a = self.capture(old)
        _, b = self.capture(new)
        for rel in ("voice/provider.json", "robot.toml"):
            self.assertEqual(a["settings"][rel]["forward"], b["settings"][rel]["says"], rel)
            self.assertNotEqual(a["settings"][rel]["says"], b["settings"][rel]["says"], rel)
        self.assertNotIn("voice/second.json", a["settings"])

    def test_links_resolve_and_small_files_carry_a_translated_digest(self):
        root = self.make("legacy")
        bin_ = root / "var/lib/lampos-tasks/.local/bin"
        bin_.mkdir(parents=True)
        (bin_ / "harness").write_text("#!/bin/sh\nexec /var/lib/lampos-tasks/h \"$@\"\n")
        (bin_ / "plain").write_text("nothing legacy\n")
        (bin_ / "abs").symlink_to("/var/lib/lampos-tasks/h")
        (bin_ / "rel").symlink_to("../../h")
        _, data = self.capture(root)
        e = data["entries"]
        want = "#!/bin/sh\nexec /var/lib/pai-tasks/h \"$@\"\n".encode()
        self.assertEqual(e["var/lib/lampos-tasks/.local/bin/harness"]["translated"],
                         __import__("hashlib").sha256(want).hexdigest())
        self.assertNotIn("translated", e["var/lib/lampos-tasks/.local/bin/plain"])
        self.assertEqual(e["var/lib/lampos-tasks/.local/bin/abs"]["resolves"],
                         "var/lib/lampos-tasks/h")
        self.assertEqual(e["var/lib/lampos-tasks/.local/bin/rel"]["resolves"],
                         "var/lib/lampos-tasks/h")

    def test_both_or_no_memory_database_is_refused(self):
        root = self.make("legacy")
        (root / s.MEMORY["renamed"]).parent.mkdir(parents=True)
        (root / s.MEMORY["renamed"]).write_bytes(b"")
        with self.assertRaises(ValueError):
            self.capture(root)

    def test_the_old_names_link_is_not_a_second_memory_database(self):
        # Train 7.2: after a move the old store name links to the new one.
        root = self.make("renamed")
        old = root / s.MEMORY["legacy"]
        old.parent.parent.mkdir(parents=True, exist_ok=True)
        old.parent.symlink_to("pai-memory")
        summary, _ = self.capture(root)
        self.assertEqual(summary["layout"], "renamed")

    def test_a_move_pointer_passes_and_any_other_link_there_blocks(self):
        def link(to):
            return dict(mode=stat.S_IFLNK | 0o777, uid=0, gid=0, attrs="", content="x",
                        resolves=to)
        base = dict(entries={})
        for to, verdict in (("var/lib/pai-bridge", "pass"), ("var/lib/elsewhere", "block")):
            after = dict(entries={"var/lib/lampos-bridge": link(to)})
            additions, _ = g.check_additions(base, base, after, "22108")
            self.assertEqual(list(additions["verdicts"]), [verdict], to)
        after = dict(entries={"var/lib/private/lampapp-x": link("var/lib/private/paiapp-x"),
                              "var/lib/lampOS/skills": link("var/lib/pai/skills")})
        additions, _ = g.check_additions(base, base, after, "22108")
        self.assertEqual(additions["counts"], {"move_pointer": 2})

    def test_the_new_builds_counters_pass_and_nothing_beside_them(self):
        base = dict(entries={})
        after = dict(entries={n: entry("x") for n in (
            "var/lib/lampOS/voice/day-tally", "var/lib/lampOS/voice/day-tally/tally.json",
            "var/lib/lampOS/voice/day-tally/.tally.lock", "var/lib/lampos-skills-state/runs.json")})
        additions, _ = g.check_additions(base, base, after, "22108")
        self.assertEqual(additions["counts"], {"new_build_counters": 4})
        for other in ("var/lib/lampos-skills-state/other.json",
                      "var/lib/lampOS/voice/day-tally/extra.txt",
                      "var/lib/lampOS/voice/day-tally/nested/person.txt",
                      "var/lib/pai/voice/day-tally/nested/tally.json"):
            after = dict(entries={other: entry("x")})
            additions, _ = g.check_additions(base, base, after, "22108")
            self.assertFalse(additions["clear"], other)
            self.assertFalse(g.new_build_counter(other), other)

    def test_requires_read_only_mount(self):
        root = self.make("legacy")
        with self.assertRaises(ValueError):
            s.capture(root, root.parent / "x")


if __name__ == "__main__":
    unittest.main()
