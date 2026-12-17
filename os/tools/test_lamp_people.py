"""Synthetic before/after stores only. Never inspect the host's lamp state."""

import json
import sqlite3
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import lamp_people as probe

A = "p-1111111111111111"
B = "p-2222222222222222"
KEY = b"k" * 32


def put(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(value if isinstance(value, str) else json.dumps(value))


def bus(root, topic, **payload):
    head = {
        "topic": topic,
        "source": "actions" if topic.startswith("speaker") else "voice",
        "enc": "json",
        "kind": "latest",
        "at_unix_ms": 10000,
    }
    put(
        root / "run/lampos-bus" / topic / "latest",
        json.dumps(head) + "\n" + json.dumps(payload),
    )


def seed(root, old):
    prefix, folder = ("lampos-", "lampOS") if old else ("pai-", "pai")
    memory = root / "var/lib" / (prefix + "memory")
    memory.mkdir(parents=True)
    db = sqlite3.connect(memory / "memory-days.sqlite3")
    db.executescript("""
        CREATE TABLE people(person TEXT PRIMARY KEY);
        CREATE TABLE entries(person TEXT REFERENCES people(person), kind TEXT, active INTEGER);
    """)
    db.executemany("INSERT INTO people VALUES (?)", [(A,), (B,)])
    db.executemany(
        "INSERT INTO entries VALUES (?,?,?)",
        [(A, "kept", 1), (B, "exchange", 1), (B, "observation", 0)],
    )
    db.commit()
    db.close()
    put(memory / A / "kept.jsonl", {"text": "private example"})
    eyes = root / "var/lib" / (prefix + "eyes")
    put(
        eyes / "people.json",
        {
            "version": 1,
            "people": [
                {"name": "Example", "id": A, "prints": [[0.25] * 128]},
                {"name": "Second", "id": B, "prints": [[0.5] * 128, [0.1] * 128]},
            ],
        },
    )
    put(eyes / "owner-voice.json", {"owner": A, "print": [0.3, 0.2]})
    put(root / "etc" / folder / "person/name", "Private Name")
    put(root / "etc" / folder / "zone.env", ("LAMP" if old else "PAI") + "_ZONE=UTC")
    put(root / "var/lib" / folder / "voice/mute/record.json", {"muted": True})
    put(root / "var/lib" / (prefix + "output-caps") / "kept-volume", "42\n")
    bus(root, "voice/mute", muted=True, muted_by="button")
    bus(root, "voice/privacy", physical_muted=False)
    bus(root, "speaker/volume", volume=33, muted=False)


class Check(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        seed(self.root, True)
        seed(self.root, False)
        self.db = self.root / "var/lib/pai-memory/memory-days.sqlite3"
        clock = patch.object(probe.time, "time_ns", return_value=10000000000)
        clock.start()
        self.addCleanup(clock.stop)
        self.before = probe.capture(self.root, "before", KEY)
        self.assertEqual(probe.compare(self.before, self.before), [])

    def check(self, key=KEY):
        return probe.compare(self.before, probe.capture(self.root, "after", key))

    def test_rename_private_counts_and_no_changes(self):
        def snapshot():
            return {
                p: (p.read_bytes(), p.stat().st_mtime_ns)
                for p in self.root.rglob("*")
                if p.is_file()
            }

        start = snapshot()
        self.assertEqual(self.check(), [])
        self.assertEqual(start, snapshot())
        self.assertTrue(self.check(b"x" * 32))
        for value in (
            A,
            B,
            "Example",
            "Private Name",
            "private example",
            "0.25",
            "UTC",
        ):
            self.assertNotIn(value, json.dumps(self.before))
        rows = sorted(self.before["people"].values(), key=lambda r: r["faces"])
        self.assertEqual([r["faces"] for r in rows], [1, 2])
        self.assertEqual(
            [rows[0][k] for k in ("voice_prints", "kept", "legacy_kept")], [1, 1, 1]
        )
        self.assertEqual(rows[1]["inactive_observation"], 1)

    def test_same_total_new_owner(self):
        db = sqlite3.connect(self.db)
        db.execute("UPDATE entries SET person=? WHERE kind='kept'", (B,))
        db.commit()
        db.close()
        self.assertTrue(self.check())

    def test_independent_losses(self):
        for name in (
            "etc/pai/person/name",
            "var/lib/pai-eyes/owner-voice.json",
            "var/lib/pai-eyes/people.json",
            "var/lib/pai-output-caps/kept-volume",
            "var/lib/pai/voice/mute/record.json",
            "run/lampos-bus/voice/privacy/latest",
            "var/lib/pai-memory/memory-days.sqlite3",
        ):
            with self.subTest(name=name):
                path = self.root / name
                raw = path.read_bytes()
                path.unlink()
                self.assertTrue(self.check())
                path.write_bytes(raw)

    def test_audio(self):
        bus(self.root, "voice/mute", muted=False)
        self.assertTrue(self.check())
        bus(self.root, "voice/mute", muted=True, muted_by="button")
        bus(self.root, "speaker/volume", volume=34, muted=False)
        self.assertTrue(self.check())
        bus(self.root, "speaker/volume", volume=33, muted=False)
        bus(self.root, "voice/privacy", physical_muted=True)
        self.assertTrue(self.check())
        bus(self.root, "voice/privacy", physical_muted=False)
        with patch.object(probe.time, "time_ns", return_value=20000000000):
            self.assertTrue(self.check())

    def test_recovery_or_symlink_fails_closed(self):
        for suffix in ("-wal", "-journal", "-shm"):
            sidecar = Path(str(self.db) + suffix)
            sidecar.touch()
            self.assertTrue(self.check())
            sidecar.unlink()
        self.db.unlink()
        self.db.symlink_to(self.root / "var/lib/lampos-memory/memory-days.sqlite3")
        self.assertTrue(self.check())
        self.assertTrue(probe.compare({}, {}))

    def test_same_count_different_print(self):
        put(
            self.root / "var/lib/pai-eyes/owner-voice.json",
            {"owner": A, "print": [0.1, 0.2]},
        )
        self.assertTrue(self.check())
