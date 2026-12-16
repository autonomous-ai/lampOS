import argparse
import contextlib
import io
import json
import sqlite3
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import lamp_check as check
import lamp_runtime as rt

MAP = json.loads((check.HERE / "rename-installed.json").read_bytes())


class Runtime(unittest.TestCase):
    def test_exact_sets(self):
        before = {
            "enabled": ["lampos.target", "lamp-openclaw-gateway.service"],
            "active": [
                "lampos.target",
                "lamp-app@one.service",
                "lamp-update.service",
                "lampos.slice",
            ],
        }
        after = {
            "enabled": ["pai.target", "pai-openclaw-gateway.service"],
            "active": [
                "pai.target",
                "pai-app@one.service",
                "lamp-update.service",
                "lampos.slice",
                "pai.slice",
            ],
        }
        self.assertEqual(rt.compare_units(before, after, MAP), [])
        after["active"].append("pai-openclaw-gateway.service")
        after["enabled"].pop()
        self.assertEqual(len(rt.compare_units(before, after, MAP)), 2)
        after["active"][-1] = "lamp-app@one.service"
        self.assertIn(
            "active extra lamp-app@one.service", rt.compare_units(before, after, MAP)
        )

    def test_systemd_queries(self):
        with patch.object(
            rt,
            "run",
            side_effect=[
                "lamp-voice.service enabled\n",
                "lamp-name.service loaded active running\n",
                "disk.service loaded failed\n",
            ],
        ) as command:
            self.assertEqual(
                rt.units(),
                {
                    "enabled": ["lamp-voice.service"],
                    "active": ["lamp-name.service"],
                    "failed": 1,
                },
            )
            for call in command.call_args_list:
                self.assertIn(call.args[1], ["list-unit-files", "list-units"])

    def test_wake_request_audio(self):
        for prefix in ("lamp", "pai"):

            def row(at, unit, text, prefix=prefix):
                return {
                    "__REALTIME_TIMESTAMP": str(at * 1000),
                    "_PID": "1",
                    "_SYSTEMD_UNIT": f"{prefix}-{unit}.service",
                    "MESSAGE": prefix + "-" + text,
                }

            hit = row(100, "name", "name: heard its name: score=0.991")
            play = row(
                200,
                "voice",
                "voice second: request 4: its answer is played: its name was heard in the room's sound",
            )
            audio = row(
                300, "voice", "voice second: request 4 first answer audio 123 ms"
            )
            self.assertTrue(rt.answered([hit, play, audio], prefix, 99, 310))
            for bad in (
                [hit, play],
                [play, audio],
                [hit, play, dict(audio, _PID="2")],
                [hit, play, dict(audio, MESSAGE=audio["MESSAGE"].replace("4 ", "5 "))],
                [hit, play, dict(audio, __REALTIME_TIMESTAMP="32000000")],
                [
                    hit,
                    dict(
                        play,
                        MESSAGE=play["MESSAGE"].replace(
                            "its name was heard", "a conversation"
                        ),
                    ),
                    audio,
                ],
            ):
                self.assertFalse(rt.answered(bad, prefix, 99, 33000))
            self.assertFalse(rt.answered([hit, play, audio], prefix, 101, 310))

    def test_update_requires_fresh_round(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d)

            def event(at, result):
                return (
                    json.dumps({"round": True, "at_unix_ms": at, "event": result})
                    + "\n"
                )

            (p / "log.jsonl.1").write_text(event(1, "up-to-date"))
            self.assertFalse(rt.update_ok(p, 1, 4))
            (p / "log.jsonl").write_text(event(3, "up-to-date"))
            self.assertTrue(rt.update_ok(p, 1, 4))
            (p / "log.jsonl.1").write_text(event(2, "unreachable"))
            self.assertFalse(rt.update_ok(p, 1, 4))

    def test_task_evidence(self):
        state = json.loads(
            (
                check.HERE.parent
                / "crates/tasks/tests/fixtures/stores/state-2026-10-21.json"
            ).read_bytes()
        )
        t = state["tasks"][0]
        t["created"]["monotonic_ms"] = 10
        target = t["launch"]["target"]
        target.update(
            engine="hermes", machine_id="12345678-0000-1111-2222-123456789abc"
        )

        def proof():
            return rt.task_answers(state, "test-boot", 5, 200, 1)

        self.assertEqual(proof(), ["hermes"])
        target["engine"] = "openclaw"
        self.assertEqual(proof(), ["openclaw"])
        for args in [
            ("previous", 5, 200, 1),
            ("test-boot", 10, 200, 1),
            ("test-boot", 5, 200, 2),
        ]:
            self.assertFalse(rt.task_answers(state, *args))
        for record, key, value in [
            (target, "machine_id", "a" * 32),
            (t["dispatch"], "joined", "other"),
            (t["dispatch"], "state", "uncertain"),
            (t["read"], "state", "failed"),
            (t["observations"][0]["data"], "answer", "  "),
            (t["observations"][0]["data"], "state", "needs-input"),
        ]:
            with patch.dict(record, {key: value}):
                self.assertFalse(proof())

    def test_store_read_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp).resolve() / "tasks.sqlite3"
            db = sqlite3.connect(path)
            db.execute("CREATE TABLE state(singleton INTEGER, snapshot BLOB)")
            db.execute("INSERT INTO state VALUES(1, ?)", (b'{"tasks":[]}',))
            db.commit()
            db.close()
            data = path.read_bytes()
            self.assertEqual(rt.read_tasks(path), {"tasks": []})
            self.assertEqual(data, path.read_bytes())
            self.assertEqual(list(path.parent.iterdir()), [path])
            Path(str(path) + "-wal").touch()
            with self.assertRaises(ValueError):
                rt.read_tasks(path)

    def test_before_after(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(check, "sample") as sample,
            patch.dict(
                "sys.modules",
                {"lamp_people": argparse.Namespace(compare=lambda a, b: [])},
            ),
        ):
            args = argparse.Namespace(phase="before", file=Path(tmp) / "base")
            r = {
                "started": True,
                "failed": 0,
                "answered": True,
                "update": True,
                "tasks": [],
                "installed": [],
                "machine": "one",
                "time": 1,
                "start": 0,
                "enabled": ["lampos.target"],
                "active": ["lampos.target"],
            }
            sample.return_value = {"runtime": r, "people": {"private": "hidden"}}
            with contextlib.redirect_stdout(io.StringIO()) as output:
                self.assertEqual(check.check(args), 0)
                self.assertEqual(args.file.stat().st_mode & 0o777, 0o600)
                with self.assertRaises(FileExistsError):
                    check.check(args)
                args.phase = "after"
                r.update(start=2, time=3, enabled=["pai.target"], active=["pai.target"])
                self.assertEqual(check.check(args), 0)
                for change in [
                    {"machine": "two"},
                    {"start": 1},
                    {"failed": 1},
                    {"answered": False},
                    {"update": False},
                    {"installed": ["hermes"]},
                    {"active": []},
                ]:
                    with patch.dict(r, change):
                        self.assertEqual(check.check(args), 1)
            self.assertNotIn("hidden", output.getvalue())


if __name__ == "__main__":
    unittest.main()
