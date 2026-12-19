import argparse
import contextlib
import io
import json
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import lamp_check as check
import lamp_runtime as rt

MAP = json.loads((check.HERE / "rename-installed.json").read_bytes())


class Runtime(unittest.TestCase):
    def test_migrated_units(self):
        timer = "lamp-journal-setup.timer"
        voice = "lampos-voice.slice"
        before = {"enabled": [timer], "active": [timer, voice]}
        after = {"enabled": [timer], "active": [timer, "pai-voice.slice"]}
        self.assertEqual(rt.compare_units(before, after, MAP), [])
        after["active"].append(voice)
        self.assertEqual(rt.compare_units(before, after, MAP), ["active extra 1"])
        after["legacy_voice_empty"] = True
        self.assertEqual(rt.compare_units(before, after, MAP), [])
        after["active"].remove("pai-voice.slice")
        self.assertEqual(rt.compare_units(before, after, MAP), ["active missing 1"])
        after["enabled"].clear()
        after["active"].remove(timer)
        self.assertEqual(
            rt.compare_units(before, after, MAP),
            ["enabled missing 1", "active missing 2"],
        )

    def test_installed_journal_pair(self):
        for kind in ("timer", "service"):
            with self.subTest(kind=kind):
                old = f"lamp-journal-setup.{kind}"
                new = f"pai-journal-setup.{kind}"
                before = {"enabled": [], "active": [old]}
                self.assertEqual(rt.compare_units(before, before, MAP), [])
                after = {"enabled": [], "active": [new]}
                self.assertEqual(
                    rt.compare_units(before, after, MAP),
                    ["active missing 1", "active extra 1"],
                )
                self.assertEqual(MAP["unit"][old], new)

    def test_camera_pair_left_as_found_and_its_helper_added(self):
        # #10152: the move leaves 21233's camera socket and template under
        # their old names, though the rename table still maps them; the
        # resident helper it adds is never extra.
        pair = ["lamp-eyes-camera.socket"]
        before = {"enabled": ["lampos.target", *pair], "active": ["lampos.target", *pair]}
        helper = "pai-eyes-camera-helper.service"
        after = {
            "enabled": ["pai.target", *pair, helper],
            "active": ["pai.target", *pair, helper],
        }
        self.assertEqual(MAP["unit"]["lamp-eyes-camera.socket"], "pai-eyes-camera.socket")
        self.assertEqual(rt.compare_units(before, after, MAP), [])
        renamed = {
            "enabled": ["pai.target", "pai-eyes-camera.socket", helper],
            "active": ["pai.target", "pai-eyes-camera.socket", helper],
        }
        self.assertEqual(
            rt.compare_units(before, renamed, MAP),
            ["enabled missing 1", "enabled extra 1", "active missing 1", "active extra 1"],
        )
        without = {"enabled": ["pai.target", *pair], "active": ["pai.target", *pair]}
        self.assertEqual(rt.compare_units(before, without, MAP), [])

    def test_voice_evidence(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            events = (
                root / "sys/fs/cgroup/lampos.slice/lampos-voice.slice/cgroup.events"
            )
            self.assertFalse(rt.legacy_voice_empty(root))
            events.parent.mkdir(parents=True)
            for data in (
                "populated 1",
                "frozen 0",
                "populated 0\npopulated 1",
                "populated 00",
            ):
                events.write_text(data)
                self.assertFalse(rt.legacy_voice_empty(root))
            events.write_text("populated 0\nfrozen 0\n")
            self.assertTrue(rt.legacy_voice_empty(root))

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
        self.assertIn("active extra 1", rt.compare_units(before, after, MAP))

    def test_private_instance_receipt_and_failure(self):
        key = b"k" * 32
        private = "private-example.with@dots"
        name = f"lamp-app@{private}.service"
        with patch.object(rt, "run", side_effect=[name, name, ""]):
            before = rt.units(key, MAP["unit"])
        self.assertNotIn(private, json.dumps(before))
        tagged = before["active"][0]
        self.assertNotEqual(tagged, rt.private_unit(name, b"z" * 32))
        self.assertEqual(rt.private_unit("lamp-app@.service", key), "lamp-app@.service")
        with patch.object(
            rt, "run", side_effect=[name.replace("lamp-", "pai-")] * 2 + [""]
        ):
            after = rt.units(key, MAP["unit"])
        self.assertEqual(rt.compare_units(before, after, MAP), [])
        after["active"] = [rt.private_unit("pai-app@different.service", key)]
        self.assertEqual(
            rt.compare_units(before, after, MAP), ["active missing 1", "active extra 1"]
        )
        after["active"] = []
        self.assertEqual(rt.compare_units(before, after, MAP), ["active missing 1"])

    def test_systemd_queries(self):
        with patch.object(
            rt,
            "run",
            side_effect=[
                "lamp-voice.service enabled\n",
                "lamp-name.service loaded active running\n",
                (
                    "disk.service loaded failed\n"
                    "lamp-resize-once.service loaded failed\n"
                    "pai-local@custom.service loaded failed\n"
                    "lamp-body.service loaded failed\n"
                    "pai-body.service loaded failed\n"
                ),
            ],
        ) as command:
            self.assertEqual(
                rt.units(b"k" * 32, MAP["unit"]),
                {
                    "enabled": ["lamp-voice.service"],
                    "active": ["lamp-name.service"],
                    "failed": 2,
                },
            )
            for call in command.call_args_list:
                self.assertIn(call.args[1], ["list-unit-files", "list-units"])

    def test_failed_product_membership(self):
        for name in (
            "lamp-hermes-gateway.service",
            "pai-openclaw-gateway.service",
            "lamp-app@private.example.service",
            "pai-setup-change@one.service",
            "lamp-update-back.timer",
        ):
            with (
                self.subTest(unit=name),
                patch.object(rt, "run", side_effect=["", "", name]),
            ):
                self.assertEqual(rt.units(b"k" * 32, MAP["unit"])["failed"], 1)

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

    def test_streamed_comparison(self):
        # Run the exact stdin script, intercepting only SSH, the guest root,
        # its clocks and systemd output. Both SQLite readers see real files.
        from test_lamp_people import put, seed

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            put(root / "etc/machine-id", "1" * 32)
            put(root / "proc/sys/kernel/random/boot_id", "test-boot")
            records = root / "var/lib/lampos-update"
            for engine in rt.AGENTS:
                put(records / (engine + "-install.json"), {"install": "installed"})
            args = argparse.Namespace(host="test", root=True, file=root / "baseline")
            for phase, now in (("before", 10000), ("after", 11000)):
                args.phase = phase
                old = phase == "before"
                seed(root, old)
                privacy = root / "run/lampos-bus/voice/privacy/latest"
                privacy.write_text(
                    privacy.read_text().replace(
                        '"at_unix_ms": 10000', f'"at_unix_ms": {now}'
                    )
                )
                dbdir = (
                    root
                    / ("var/lib/lampos-tasks" if old else "var/lib/pai-tasks")
                    / "store"
                )
                dbdir.mkdir(parents=True)
                state = json.loads(
                    (
                        check.HERE.parent
                        / "crates/tasks/tests/fixtures/stores/state-2026-10-21.json"
                    ).read_bytes()
                )
                template = state["tasks"][0]
                state["tasks"] = []
                for i, engine in enumerate(rt.AGENTS):
                    task = json.loads(json.dumps(template))
                    task["id"] = i + (1 if old else 3)
                    task["launch"]["target"].update(
                        engine=engine, machine_id="12345678-0000-1111-2222-123456789abc"
                    )
                    task["created"]["monotonic_ms"] = now - 300
                    task["observations"][0]["observed"]["monotonic_ms"] = now - 100
                    state["tasks"].append(task)
                state["next_task_id"] = task["id"] + 1
                db = sqlite3.connect(dbdir / "tasks.sqlite3")
                db.execute("CREATE TABLE state(singleton INTEGER, snapshot BLOB)")
                db.execute(
                    "INSERT INTO state VALUES(1, ?)", (json.dumps(state).encode(),)
                )
                db.commit()
                db.close()
                put(
                    records / "log.jsonl",
                    {"round": True, "at_unix_ms": now - 100, "event": "up-to-date"},
                )
                events = (
                    root / "sys/fs/cgroup/lampos.slice/lampos-voice.slice/cgroup.events"
                )
                events.parent.mkdir(parents=True, exist_ok=True)
                events.write_text("populated 0\nfrozen 0\n")
                prelude = f"""
import time, subprocess, json
now = {now}
time.time_ns = time.monotonic_ns = lambda: now * 1000000
time.CLOCK_BOOTTIME = 7
time.clock_gettime_ns = lambda _: now * 1000000
def run(cmd, **kwargs):
    prefix = 'lamp' if phase == 'before' else 'pai'
    if cmd[0] == 'systemctl':
        if cmd[1] == 'show':
            text = str((now - 500)*1000)
        elif cmd[-1] == '--state=failed':
            # Unrelated failures on the office lamp and Bookworm image.
            text = chr(10).join(n + ' loaded failed failed' for n in ('run-rpc_pipefs.mount', 'smartmontools.service', 'lamp-resize-once.service'))
        else:
            text = 'lampos.target' if phase == 'before' else 'pai.target'
            text += chr(10) + 'lamp-journal-setup.timer'
            if cmd[-1] == '--state=active':
                text += chr(10) + 'lampos-voice.slice'
                if phase == 'after':
                    text += chr(10) + 'pai-voice.slice'
            text += chr(10) + prefix + '-app@private-example.service'
    else:
        assert cmd[0] == 'journalctl'
        events = ['name: heard its name: score=0.96', 'voice second: request 2: its answer is played: its name was heard plainly', 'voice second: request 2 first answer audio 44 ms']
        text = chr(10).join(json.dumps(dict(__REALTIME_TIMESTAMP=str((now-200+i)*1000), _PID='1', _SYSTEMD_UNIT=prefix+('-name.service' if not i else '-voice.service'), MESSAGE=prefix+'-'+event)) for i,event in enumerate(events))
    return subprocess.CompletedProcess(cmd,0,text)
subprocess.run = run
"""
                real_run = subprocess.run

                def transport(
                    cmd, *, input, prelude=prelude, real_run=real_run, **kwargs
                ):
                    self.assertEqual(cmd[-4:], ["python3", "-I", "-B", "-"])
                    source = prelude + input.replace(
                        "capture(Path('/'),", f"capture(Path({str(root)!r}),"
                    )
                    result = real_run(
                        [sys.executable, "-I", "-B", "-"], input=source, **kwargs
                    )

                    self.assertNotIn("private-example", result.stdout)
                    return result

                with (
                    patch.object(check.subprocess, "run", transport),
                    contextlib.redirect_stdout(io.StringIO()) as out,
                ):
                    code = check.check(args)
                self.assertEqual(code, 0, out.getvalue())
                self.assertNotIn(
                    "private example", args.file.read_text() + out.getvalue()
                )
                self.assertNotIn(template["launch"]["prompt"], args.file.read_text())
                self.assertNotIn("private-example", args.file.read_text())
                if not old:
                    with patch.object(check.subprocess, "run", transport):
                        receipt = check.sample(
                            args,
                            bytes.fromhex(json.loads(args.file.read_text())["key"]),
                            None,
                        )
                    receipt["runtime"]["active"].remove("pai-voice.slice")
                    with (
                        patch.object(check, "sample", return_value=receipt),
                        contextlib.redirect_stdout(io.StringIO()) as failure,
                    ):
                        self.assertEqual(check.check(args), 1)
                    self.assertEqual(
                        failure.getvalue().splitlines()[-1], "FAIL active missing 1"
                    )
                    self.assertNotIn("private-example", failure.getvalue())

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
