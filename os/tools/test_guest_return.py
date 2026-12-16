import base64
import json
import shutil
import tempfile
import unittest
from subprocess import CompletedProcess
from unittest.mock import patch
from pathlib import Path

from guest_return import BUNDLE, SKILLS, capture, compare, healthy_parts, main, observe, people, sha


class ReturnTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.records = self.root / "var/lib/lampos-update"
        self.records.mkdir(parents=True)
        self.path = self.root / SKILLS[1:] / "one/SKILL.md"
        self.path.parent.mkdir(parents=True)
        (self.records / "migration-kept.json").write_text("{}")
        (self.records / "rename-data.json").write_text('{"phase":"Committed","sequence":1}')

    def stage(self, seq, text, stale=False, missing=False, skills_only=False, stale_unit=False):
        blob = json.dumps(dict(files=[dict(path="one/SKILL.md", text=text)])).encode()
        (self.root / BUNDLE).write_bytes(blob)
        build = dict(sequence=seq, commit="a"*40)
        unit = self.root / "etc/systemd/system/pai-health.service"
        unit.parent.mkdir(parents=True, exist_ok=True)
        description = "changed" if seq == 2 and not skills_only else "original"
        health = f"[Unit]\nDescription={description}\n".encode()
        if not stale_unit:
            unit.write_bytes(health)
        manifest = dict(**build, files=[dict(name=BUNDLE, sha256=sha(blob))],
                        units=[dict(lamp="product", unit=unit.name, sha256=sha(health)),
                               dict(lamp="product", unit="pai-body.service", sha256="1"*64),
                               dict(lamp="product", unit="pai-voice.service", sha256="2"*64)])
        data = json.dumps(dict(manifest=base64.b64encode(json.dumps(manifest).encode()).decode())).encode()
        (self.root / "lampos-manifest.json").write_bytes(data)
        if not stale:
            self.path.write_text(text)
        state = dict(installed=build, previous=dict(sequence=0 if skills_only else seq-1, commit="a"*40),
                     settings={} if missing else {SKILLS+"one/SKILL.md": sha(text.encode())})
        (self.records / "state.json").write_text(json.dumps(state))
        receipt = dict(sequence=seq, github_envelope_sha256=sha(data))
        (self.records / "rollout.json").write_text(json.dumps(dict(receipt=receipt)))
        intent = {"pai-health.service", "pai-body.service", "pai-voice.service"}
        return capture(self.root, sha(data), self.root, {"pai.target", "pai-health.service",
                       "pai-voice.service"}, intent, intent, {"voice"})

    def test_host_requires_independent_export_for_every_capture(self):
        args = []
        for seq, text in enumerate(("old", "new", "old"), 1):
            sample = self.stage(seq, text)
            folder = self.root / str(seq)
            folder.mkdir()
            for name in ("lampos-manifest.json", BUNDLE):
                shutil.copy(self.root / name, folder)
            path = folder / "capture.json"
            path.write_text(json.dumps(sample))
            args.extend((path, folder, sample["pin"]))
        self.assertEqual(len(main("update", *args)["update"]), 3)
        with self.assertRaises(ValueError):
            main("update", *args[::3])
        for offset in (0, 3, 6):
            path = args[offset]
            original = json.loads(path.read_bytes())
            for key, wrong in (("skills", {SKILLS+"one/SKILL.md": "0"*64}),
                               ("health", "0"*64), ("pin", "0"*64),
                               ("installed", dict(original["installed"], sequence=99)),
                               ("unchanged", "0"*64), ("payload", "0"*64)):
                path.write_text(json.dumps(dict(original, **{key: wrong})))
                with self.assertRaisesRegex(ValueError, "wrong signed"):
                    main("update", *args)
            path.write_text(json.dumps(original))
            wrong_pin = list(args)
            wrong_pin[offset+2] = "0"*64
            with self.assertRaisesRegex(ValueError, "envelope pin mismatch"):
                main("update", *wrong_pin)
        (args[4] / BUNDLE).write_text("substituted")
        with self.assertRaisesRegex(ValueError, "wrong product skills bundle"):
            main("update", *args)

    def test_recovery_and_regression(self):
        a, b, c = self.stage(1, "old"), self.stage(2, "new"), self.stage(3, "old")
        for key, name in (("active", "pai-body.service"), ("healthy", "body")):
            recovered = b[key] + [name]
            self.assertEqual(len(compare(a, dict(b, **{key: recovered}),
                                         dict(c, **{key: recovered}))), 3)
            with self.assertRaises(ValueError):
                compare(a, dict(b, **{key: recovered}), c)
        for key in ("enabled", "wanted", "healthy", "active"):
            with self.assertRaises(ValueError):
                compare(a, dict(b, **{key: []}), c)

    def test_unrelated_system_units_do_not_count(self):
        a = self.stage(1, "old")
        other = {"smartmontools.service", "run-rpc_pipefs.mount", "pai-foreign.service"}
        self.assertEqual(capture(self.root, a["pin"], self.root, set(a["active"]) | other,
                                 set(a["enabled"]) | other, set(a["wanted"]) | other,
                                 set(a["healthy"])), a)
        with self.assertRaises(ValueError):
            capture(self.root, a["pin"], self.root, set(a["active"]) | {"lampos.target"},
                    set(a["enabled"]), set(a["wanted"]), set(a["healthy"]))

    def test_lost_installer_units_from_capture(self):
        for unit in ("pai-setup-done.path", "pai-region.path", "pai.slice",
                     "pai-parts.slice", "pai-voice.slice"):
            for fields in (("active",), ("enabled",), ("wanted",), ("active", "enabled")):
                with self.subTest(unit=unit, fields=fields):
                    a = self.stage(1, "old")
                    observed = [set(a[key]) | ({unit} if key in fields else set())
                                for key in ("active", "enabled", "wanted", "healthy")]
                    first = capture(self.root, a["pin"], self.root, *observed)
                    b, c = self.stage(2, "new"), self.stage(3, "old")
                    with self.assertRaises(ValueError):
                        compare(first, b, c)

    def test_incomplete_earlier_capture_is_refused(self):
        a, b, c = self.stage(1, "old"), self.stage(2, "new"), self.stage(3, "old")
        for stage in (a, b, c):
            stage.pop("unit_inventory", None)
        with self.assertRaises(ValueError):
            compare(a, b, c)

    def test_guest_observation(self):
        report = json.dumps(dict(health=dict(level="warn", missing=[], items=[
            dict(name="body", level="warn", age_ms=20, message="private"),
            dict(name="voice", level="ok", age_ms=20)])))
        with patch("guest_return.subprocess.check_output", side_effect=[
            "pai.target loaded active active Lamp\npai-health.service loaded active running Health",
            "pai-health.service enabled enabled", "pai-health.service pai.slice network.target"
        ]) as query, patch("guest_return.subprocess.run", return_value=CompletedProcess([], 1, report)):
            self.assertEqual(observe(), ({"pai.target", "pai-health.service"},
                                        {"pai-health.service"}, {"pai-health.service", "pai.slice"}, {"voice"}))
            for call in query.call_args_list[:2]:
                self.assertIn("pai.slice", call.args[0])
                self.assertIn("pai-*", call.args[0])

    def test_only_healthy_names_are_kept(self):
        items = [dict(name="body", level="error", age_ms=5),
                 dict(name="voice", level="ok", age_ms=75, message="private")]
        report = dict(items=items, missing=["air"], level="error")
        data = json.dumps(dict(health=report))
        self.assertEqual(healthy_parts(data, 2), {"voice"})
        for bad in (None, dict(level="error", items=[], missing=[]),
                    dict(report, items=items[::-1]), dict(report, items=items[:1]*2),
                    dict(report, missing=["air", "air"]), dict(report, missing=["voice"]),
                    dict(report, items=items[1:])):
            with self.assertRaises(ValueError):
                healthy_parts(json.dumps(dict(health=bad)), 2)
        with self.assertRaises(ValueError):
            healthy_parts(data, 0)

    def test_heartbeat_boundary_and_selftest(self):
        def read(name, age, level="ok"):
            item = dict(name=name, level=level, age_ms=age)
            report = dict(level=level, items=[item], missing=[])
            return healthy_parts(json.dumps(dict(health=report)), 0 if level == "ok" else 2)

        self.assertEqual(read("voice", 5000), {"voice"})
        self.assertEqual(read("voice", 5001), set())
        self.assertEqual(read("selftest", 65000), {"selftest"})
        self.assertEqual(read("selftest", 65000, "error"), set())
        for age in (-1, None, True, 2**64):
            with self.assertRaises(ValueError):
                read("voice", age)

    def test_return(self):
        a, b, c = self.stage(1, "old"), self.stage(2, "new"), self.stage(3, "old")
        self.assertEqual(len(compare(a, b, c)), 3)
        for field, wrong in [("previous", None), ("active", []), ("migration", 2), ("payload", "")]:
            with self.assertRaises(ValueError):
                compare(a, b, dict(c, **{field: wrong}))
        with self.assertRaises(ValueError):
            compare(a, self.stage(2, "old"), c)

    def test_skills_only_is_diagnostic(self):
        stages = [self.stage(i, text, skills_only=True)
                  for i, text in enumerate(("old", "new", "old"), 1)]
        self.assertEqual(len(compare(*stages, skills_only=True)), 3)
        with self.assertRaises(ValueError):
            compare(*stages)
        with self.assertRaises(ValueError):
            compare(stages[0], dict(stages[1], previous=None), stages[2], skills_only=True)

    def test_stale_service_and_armed_barrier(self):
        self.stage(1, "old")
        with self.assertRaises(ValueError):
            self.stage(2, "new", stale_unit=True)
        (self.root / "etc/systemd/system/.lampos-rename-fence").touch()
        with self.assertRaises(ValueError):
            self.stage(2, "new")

    def test_stale_or_unrecorded(self):
        self.stage(1, "old")
        for option in ("stale", "missing"):
            with self.assertRaises(ValueError):
                self.stage(2, "new", **{option: True})
        (self.records / "journal.json").touch()
        with self.assertRaises(ValueError):
            self.stage(3, "old")

    def test_person_changes(self):
        before = [[1, 1, "a"*64], [1, 1, "b"*64]]
        after = [[0, 0, None], before[1]]
        written = [after[0], [2, 1, "c"*64]]
        args = [before, before, before, after, after, written, after, written]
        self.assertEqual(people(*args), [after, written])
        for index, bad in [(4, before), (6, written), (7, after), (7, [before[0], written[1]]),
                           (7, [after[0], [2, 1, "d"*64]])]:
            with self.assertRaises(ValueError):
                people(*args[:index], bad, *args[index+1:])
