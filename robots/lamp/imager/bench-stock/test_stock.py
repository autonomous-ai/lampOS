import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch

from observe import RESIZE, expanded, first_boot, seed, skills, start_memory
from prepare import REPO, PINS, make_fixture, STABLE, prepare, sha


class Stock(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()

    @patch("observe.subprocess.run")
    @patch("observe.os.path.lexists", return_value=False)
    @patch("observe.time.monotonic", side_effect=[0, 31])
    def test_memory_timeout_stops_the_writer(self, clock, exists, run):
        with self.assertRaisesRegex(ValueError, "socket"):
            start_memory()
        self.assertEqual([c.args[0] for c in run.call_args_list], [
            ["systemctl", "start", "lamp-memory.service"],
            ["systemctl", "stop", "lamp-memory.service"],
        ])

    def test_expansion_requires_whole_disk(self):
        import struct
        block = bytearray(1024)
        block[56:58] = b"\x53\xef"
        struct.pack_into("<I", block, 24, 2)
        struct.pack_into("<I", block, 4, 8388608)
        expanded(block, 32 * 1024**3)
        with self.assertRaises(ValueError):
            expanded(block, 33 * 1024**3)

    def test_first_boot_requires_stock_files_and_empty_config(self):
        config = self.root / "etc/lampOS"
        config.mkdir(parents=True)
        units = self.root / "etc/systemd/system"
        wants = units / "multi-user.target.wants"
        wants.mkdir(parents=True)
        commands = self.root / "usr/local/bin"
        commands.mkdir(parents=True)
        for name in RESIZE:
            (commands / name).write_bytes(b"script")
            unit = name + ".service"
            (units / unit).write_bytes(b"unit")
            (wants / unit).symlink_to("/etc/systemd/system/" + unit)
        pins = {name: (sha(b"unit"), sha(b"script")) for name in RESIZE}
        with patch.dict(RESIZE, pins):
            (commands / "resize-once").write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "resize file"):
                first_boot(self.root)
            self.assertEqual(len(list(self.root.rglob("*resize-once*"))), 6)
            (commands / "resize-once").write_bytes(b"script")
            first_boot(self.root)
        self.assertFalse(list(self.root.rglob("*resize-once*")))
        key = config / "policy/jev.key"
        self.assertEqual(key.stat().st_mode & 0o777, 0o600)
        self.assertEqual(len(bytes.fromhex(key.read_text())), 32)
        body = (config / "body/lamp.env").read_text()
        self.assertIn("text='" + body.rstrip() + "'",
                      (REPO / "os/deploy/factory/steps-test.sh").read_text())
        with self.assertRaisesRegex(ValueError, "clean Body"):
            first_boot(self.root)

    def test_stage_only_verified_inputs(self):
        release = self.root / "release"
        release.mkdir()
        out = self.root / "out"
        (release / "lampos-manifest.json").write_bytes(b"{}")
        (release / "lamp-update").write_bytes(b"wrong")
        (release / "lamp-product-skills").write_bytes(b"wrong")
        (release / "unlisted").write_bytes(b"ignore")
        with self.assertRaisesRegex(ValueError, "envelope"):
            prepare(21233, release, out)
        manifest = dict(sequence=21233, commit="a" * 40, files=[
            dict(name="lamp-update", sha256=sha(b"cli"), size=3),
            dict(name="lamp-product-skills", sha256=sha(b"skills"), size=6),
        ])
        with patch.dict(PINS, {21233: sha(b"{}")}), patch.dict(STABLE, verified=lambda *_: manifest):
            with self.assertRaisesRegex(ValueError, "updater"):
                prepare(21233, release, out)
            (release / "lamp-update").write_bytes(b"cli")
            with self.assertRaisesRegex(ValueError, "skills"):
                prepare(21233, release, out)
            (release / "lamp-product-skills").write_bytes(b"skills")
            prepare(21233, release, out)
            for name in ("memory-days.sqlite3", "people.json"):
                self.assertIn(f"{sha((out / name).read_bytes())}  {name}\n",
                              (out / "stock.sha256").read_text())
            self.assertFalse((out / "unlisted").exists())
            with self.assertRaises(FileExistsError):
                prepare(21233, release, out)

    def test_seed_and_refuse_repeat(self):
        source = self.root / "source"
        source.mkdir()
        make_fixture(source)
        self.assertEqual(sorted(x.name for x in source.iterdir()), ["memory-days.sqlite3", "people.json"])
        seed(self.root, source)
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
            seed(self.root, source)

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
