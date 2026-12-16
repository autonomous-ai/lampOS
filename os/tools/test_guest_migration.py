"""Offline contract tests. No guest, private key, network or system service."""
import base64
import contextlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import guest_migration as m
import guest_s3 as s3


def encoded(value):
    return base64.b64encode(json.dumps(value).encode()).decode()


class Guard(unittest.TestCase):
    def test_refuses_wrong_machine_marker_and_hostname(self):
        with patch.object(m.sys, "platform", "linux"), patch.object(m.os, "uname") as uname, \
                patch.object(m.os, "getuid", return_value=0), patch.object(Path, "read_text") as read, \
                patch.object(subprocess, "run") as run:
            uname.return_value.machine = "aarch64"
            uname.return_value.nodename = "lamp-f3a7"
            read.return_value = "no marker"
            with self.assertRaises(ValueError):
                m.synthetic()
            run.assert_not_called()
            read.side_effect = ["synthetic stores only", "m3-trusted-test",
                                "synthetic stores only", "lamp-f3a7"]
            with self.assertRaises(ValueError):
                m.synthetic()
            self.assertEqual(m.synthetic(), "lamp-f3a7")
            run.assert_called_with(["systemd-detect-virt", "--vm", "--quiet"], check=True)


class Bench(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))
        self.enterContext(patch.multiple(m, ROOT=self.root, BUILD=self.root, RECORDS=self.root))
        self.enterContext(patch.object(m, "synthetic", return_value="lamp-000a"))
        self.enterContext(patch.object(m, "public_key", return_value=bytes(32)))
        self.enterContext(patch.object(Path, "is_file", return_value=True))
        self.enterContext(patch.object(m.os.path, "lexists", return_value=False))
        self.run_command = self.enterContext(patch.object(subprocess, "run", side_effect=self.execute))
        self.old = dict(sequence=21233, commit="0"*40)
        self.new = dict(sequence=21600, commit="1"*40)
        self.key = m.sha(bytes(32))[:16]
        self.envelope = json.dumps(dict(key=self.key, manifest=encoded(
            dict(**self.new, channel="lamp-voice", files_url=m.CHANNEL))))
        self.pin = m.sha(self.envelope.encode())
        (self.root / m.ENV).write_text(self.envelope)
        self.grant = dict(audience="gate", sequence=21600, github_envelope_sha256=self.pin,
                          cdn_envelope_sha256=self.pin,
                          gate_ids=[m.sha(b"lampos-rollout/1\0lamp-000a")])
        self.write(m.GRANT, dict(key=self.key, authorization=encoded(self.grant)))
        self.write("state.json", dict(installed=self.old))

    def write(self, name, value):
        (self.root / name).write_text(json.dumps(value))

    def execute(self, argv, check):
        self.assertTrue(check)
        job = dict(release=self.envelope, old=dict(installed=self.old))
        if argv[1] == "migrate":
            self.write("state.json", dict(previous=self.old, installed=self.new))
            self.write("migration-kept.json", job)
            self.write("rename-data.json", dict(phase="Committed", sequence=self.new["sequence"]))
        elif argv[1] == "migrate-back":
            self.write("state.json", dict(installed=self.old))
            self.write("migration-reversed.json", job)

    def test_each_leg_uses_installed_commands_in_order(self):
        for leg, baseline in [(leg, seq) for leg in m.LEGS for seq in (21233, 21434)]:
            self.old["sequence"] = baseline
            self.write("state.json", dict(installed=self.old))
            self.run_command.reset_mock()
            m.migrate(leg, self.pin)
            self.assertEqual([c.args[0] for c in self.run_command.call_args_list], [
                ["/opt/lampOS/update/current/lamp-update", command,
                 "--channel-url", "file:///opt/pai-bench/build/", "--release-sha256", self.pin]
                for command in ("migration-check", "migrate")])

    def test_wrong_grant_never_switches_even_if_check_succeeds(self):
        for field, value in (("audience", "stable"), ("gate_ids", []), ("sequence", 21525),
                             ("cdn_envelope_sha256", "a"*64)):
            self.write(m.GRANT, dict(key=self.key, authorization=encoded({**self.grant, field: value})))
            with self.assertRaises(ValueError):
                m.migrate("S1", self.pin)
            self.assertEqual(self.run_command.call_args.args[0][1], "migration-check")
        self.assertEqual(self.run_command.call_count, 4)

    def test_wrong_pin_never_starts(self):
        with self.assertRaises(ValueError):
            m.migrate("S1", "a"*64)
        self.run_command.assert_not_called()

    def test_wrong_key_and_old_release(self):
        with patch.object(m, "public_key", return_value=b"x"*32):
            with self.assertRaisesRegex(ValueError, "key id"):
                m.migrate("S1", self.pin)
        for seq, url in [(21525, m.CHANNEL), (21600, "https://example.invalid/")]:
            env = dict(key=self.key, manifest=encoded(
                dict(sequence=seq, commit="1"*40, channel="lamp-voice", files_url=url)))
            self.write(m.ENV, env)
            with self.assertRaisesRegex(ValueError, "fresh bench"):
                m.migrate("S1", m.digest(self.root / m.ENV))
        self.run_command.assert_not_called()

    def test_missing_grant_reaches_production_check(self):
        (self.root / m.GRANT).unlink()
        self.run_command.side_effect = subprocess.CalledProcessError(1, "migration-check")
        with self.assertRaises(subprocess.CalledProcessError):
            m.migrate("S7", self.pin)
        self.run_command.assert_called_once()
        self.assertEqual(self.run_command.call_args.args[0][1], "migration-check")

    def test_failed_check_stops_and_no_fallback_after_failed_switch(self):
        for n in (1, 2):
            self.run_command.reset_mock()
            self.run_command.side_effect = [None]*(n-1) + [subprocess.CalledProcessError(86, "cut")]
            with self.assertRaises(subprocess.CalledProcessError):
                m.migrate("S6", self.pin)
            self.assertEqual(self.run_command.call_count, n)

    def test_mutating_check_stops_before_switch(self):
        self.run_command.side_effect = lambda *a, **kw: self.write("state.json", {})
        with self.assertRaisesRegex(ValueError, "changed during admission"):
            m.migrate("S2", self.pin)
        self.run_command.assert_called_once()

    def test_legacy_helper_receipt_does_not_count(self):
        self.write("rename-data.json", dict(phase="Committed", sequence=21600))
        self.run_command.side_effect = None
        with self.assertRaises(FileNotFoundError):
            m.migrate("S5", self.pin)

    def test_wrong_release_or_fence_blocks_success(self):
        m.migrate("S4", self.pin)
        with self.assertRaises(ValueError):
            m.committed(self.new, "0"*64)
        with patch.object(m.os.path, "lexists", return_value=True):
            with self.assertRaises(ValueError):
                m.committed(self.new, self.pin)

    def test_offline_reversal_needs_no_channel(self):
        (self.root / m.ENV).unlink()
        (self.root / m.GRANT).unlink()
        m.restore(self.pin)
        self.run_command.assert_called_once_with(
            [str(m.UPDATER), "migrate-back", "--release-sha256", self.pin], check=True)

    def test_second_round_follows_pinned_release(self):
        self.assertEqual(s3.successor(self.new), dict(sequence=21601, commit=self.new["commit"]))
        self.assertEqual(s3.cold_model(b"x", 21437), b"x\x72\x0b\x0a\x02s3\x12\x0521437")
        self.assertTrue(s3.cold_model(b"x", 100000).endswith(b"\x06100000"))


if __name__ == "__main__":
    unittest.main()
