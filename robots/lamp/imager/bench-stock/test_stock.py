import json
from pathlib import Path
import sqlite3
import tempfile
import unittest

from observe import seed, skills
from prepare import REPO, sha


class Stock(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()

    def test_seed_and_refuse_repeat(self):
        schema = (REPO / "os/crates/memory/src/days.sql").read_text()
        seed(self.root, schema)
        with sqlite3.connect(self.root / "lampos-memory/memory-days.sqlite3") as db:
            ids = dict(db.execute("SELECT person, next_id FROM people"))
            self.assertEqual(len(ids), 5)
            self.assertEqual(db.execute("SELECT count(*) FROM entries").fetchone(), (4,))
            self.assertEqual(db.execute("PRAGMA integrity_check").fetchone(), ("ok",))
            self.assertFalse(list(db.execute("PRAGMA foreign_key_check")))
        db.close()
        faces = json.loads((self.root / "lampos-eyes/people.json").read_bytes())["people"]
        self.assertEqual(len({f["id"] for f in faces if f["id"] in ids}), 3)
        with self.assertRaises(ValueError):
            seed(self.root, schema)

    def test_both_layouts_require_content_and_receipts(self):
        bundle = dict(format="lampos-skills/1", files=[dict(path="dance/SKILL.md", text="a")])
        for name in ("lampOS", "pai"):
            path = f"/var/lib/{name}/skills/dance/SKILL.md"
            doc = self.root / path[1:]
            doc.parent.mkdir(parents=True)
            doc.write_bytes(b"a")
            state = dict(settings={})
            with self.assertRaisesRegex(ValueError, "receipt"):
                skills(self.root, bundle, state, name)
            state["settings"][path] = sha(b"a")
            skills(self.root, bundle, state, name)
            doc.write_bytes(b"b")
            with self.assertRaisesRegex(ValueError, "content"):
                skills(self.root, bundle, state, name)


if __name__ == "__main__":
    unittest.main()
