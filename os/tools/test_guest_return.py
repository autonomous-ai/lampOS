import base64
import json
import tempfile
import unittest
from pathlib import Path

from guest_return import BUNDLE, SKILLS, capture, compare, people, sha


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

    def stage(self, seq, text, stale=False, missing=False):
        blob = json.dumps(dict(files=[dict(path="one/SKILL.md", text=text)])).encode()
        (self.root / BUNDLE).write_bytes(blob)
        build = dict(sequence=seq, commit="a"*40)
        manifest = dict(**build, files=[dict(name=BUNDLE, sha256=sha(blob))])
        data = json.dumps(dict(manifest=base64.b64encode(json.dumps(manifest).encode()).decode())).encode()
        (self.root / "lampos-manifest.json").write_bytes(data)
        if not stale:
            self.path.write_text(text)
        state = dict(installed=build, previous=dict(sequence=seq-1, commit="a"*40),
                     settings={} if missing else {SKILLS+"one/SKILL.md": sha(text.encode())})
        (self.records / "state.json").write_text(json.dumps(state))
        receipt = dict(sequence=seq, github_envelope_sha256=sha(data))
        (self.records / "rollout.json").write_text(json.dumps(dict(receipt=receipt)))
        return capture(self.root, sha(data), self.root, {"pai.target", "pai-voice.service",
                                                         "pai-expression.service", "pai-body.service"})

    def test_return(self):
        a, b, c = self.stage(1, "old"), self.stage(2, "new"), self.stage(3, "old")
        self.assertEqual(len(compare(a, b, c)), 3)
        for field, wrong in [("previous", None), ("active", []), ("migration", 2), ("payload", "")]:
            with self.assertRaises(ValueError):
                compare(a, b, dict(c, **{field: wrong}))
        with self.assertRaises(ValueError):
            compare(a, self.stage(2, "old"), c)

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
