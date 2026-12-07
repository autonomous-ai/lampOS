import json
import tempfile
import unittest
from contextlib import ExitStack
from pathlib import Path
from unittest.mock import patch

import kr3_voice_identity as identity


class IdentityTests(unittest.TestCase):
    def setUp(self):
        stack = ExitStack()
        self.addCleanup(stack.close)
        root = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        self.proc = root / "proc"
        self.exe = root / "lamp-voice"
        self.exe.write_bytes(b"synthetic release executable")
        boot = self.proc / "sys/kernel/random/boot_id"
        boot.parent.mkdir(parents=True)
        boot.write_text("aaaa1111-2222-3333-4444-555566667777")
        self.state = root / "state.json"
        self.release = {"sequence": identity.SEQUENCE, "commit": identity.COMMIT}
        self.state.write_text(json.dumps({"installed": self.release}))
        self.unitfile = root / "lamp-voice.service"
        self.unitfile.write_text("[Service]")
        self.props = {
            "MainPID": "10",
            "InvocationID": "1" * 32,
            "FragmentPath": str(self.unitfile),
            "DropInPaths": "",
        }
        for pid, args in (
            (10, ["voice", "serve"]),
            (12, ["voice", "worker", "second"]),
        ):
            p = self.proc / str(pid)
            p.mkdir()
            (p / "exe").symlink_to(self.exe)
            (p / "cmdline").write_bytes(b"\0".join(s.encode() for s in args) + b"\0")
            (p / "stat").write_text(
                f"{pid} (odd ) name) S " + "0 " * 18 + f"{pid * 1000} 0"
            )
        children = self.proc / "10/task/11/children"
        children.parent.mkdir(parents=True)
        children.write_text("12")
        stack.enter_context(
            patch.multiple(
                identity,
                PROC=self.proc,
                STATE=self.state,
                EXE=self.exe,
                VOICE=identity.sha(self.exe),
            )
        )
        self.unit = stack.enter_context(
            patch.object(identity, "unit", return_value=self.props)
        )
        stack.enter_context(patch("socket.gethostname", return_value="lamp-dbda"))

    def test_snapshot_and_comparison(self):
        snap = identity.snapshot("lamp-dbda")
        self.assertEqual(snap["pids"], {"coordinator": 10, "second": 12})
        self.assertEqual(snap["start_ticks"], {"coordinator": 10000, "second": 12000})
        self.assertEqual(snap, identity.snapshot("lamp-dbda"))
        self.unitfile.write_text("changed")
        self.assertNotEqual(snap, identity.snapshot("lamp-dbda"))

    def test_wrong_build_or_unexpected_host(self):
        with self.assertRaises(ValueError):
            identity.snapshot("lamp-52e6")
        self.state.write_text('{"installed":{"sequence":18217,"commit":"old"}}')
        with self.assertRaises(ValueError):
            identity.snapshot("lamp-dbda")

    def test_worker_replacement(self):
        wrong = self.proc / "12/exe"
        wrong.unlink()
        wrong.write_bytes(b"other")
        with self.assertRaises(ValueError):
            identity.snapshot("lamp-dbda")

    def test_invocation_changed_during_snapshot(self):
        self.unit.side_effect = [self.props, dict(self.props, InvocationID="2" * 32)]
        with self.assertRaises(ValueError):
            identity.snapshot("lamp-dbda")
