import copy
import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import arm_settings as arm


class Settings(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        boot = self.root / "sys/kernel/random/boot_id"
        boot.parent.mkdir(parents=True)
        boot.write_text("12345678-1234-1234-1234-123456789abc")
        self.flags = b"LAMP_SIMPLE_CALL=on\0LAMP_SECOND_STAGE_CLOCKS=on\0LAMP_SECOND_PREPARED=on\0LAMP_TEST_SECRET=PRIVATE\0"
        self.digest = hashlib.sha256(b"executable").hexdigest()
        for pid, mode in ((20, b""), (30, b"LAMP_SECOND_PAUSE_CHAT=end\0")):
            folder = self.root / str(pid)
            folder.mkdir()
            (folder / "exe").write_bytes(b"executable")
            (folder / "environ").write_bytes(self.flags + mode)
            (folder / "cmdline").write_bytes(b"voice\0--example\0")
        self.rows = [
            self.observe(20, 1),
            self.observe(20, 3),
            self.observe(30, 5),
            self.observe(30, 7),
        ]

    def observe(self, pid, at, replacement=None, mode=arm.MODE):
        before = (pid, f"{pid:032x}")
        after = before if replacement is None else replacement
        with (
            patch.object(arm.socket, "gethostname", return_value="lamp-dbda.local"),
            patch.object(arm, "service", side_effect=[before, after]),
            patch.object(arm.time, "time_ns", side_effect=[at * 100, at * 100 + 5]),
        ):
            return arm.snapshot(self.root, mode)

    def test_both_block_orders_bind_running_flags_without_exporting_values(self):
        for rows in (
            self.rows,
            [
                self.observe(20, 5),
                self.observe(20, 7),
                self.observe(30, 1),
                self.observe(30, 3),
            ],
        ):
            result = arm.compare(self.digest, *rows)
            self.assertEqual(
                (result["simple_call"], result["provider_clocks"]), ("on", "on")
            )
            self.assertNotIn("PRIVATE", json.dumps([result, rows]))
            self.assertNotIn("LAMP_TEST_SECRET", json.dumps(rows))

    def test_chat_tail_alone_changes_and_friday_mode_cannot_pass(self):
        path = self.root / "30/environ"
        valid = self.flags + b"LAMP_SECOND_CHAT_HTTP_TAIL=on\0"
        for extra in (b"", b"LAMP_SECOND_PAUSE_CHAT=end\0", b"LAMP_OTHER=off\0"):
            path.write_bytes(valid + extra)
            samples = [self.observe(pid, at, mode=arm.TAIL)
                       for pid, at in ((20, 1), (20, 3), (30, 5), (30, 7))]
            if extra:
                with self.assertRaises(ValueError):
                    arm.compare(self.digest, *samples, mode=arm.TAIL)
            else:
                self.assertEqual(arm.compare(self.digest, *samples, mode=arm.TAIL)["simple_call"], "on")
                with self.assertRaises(ValueError):
                    arm.compare(self.digest, *samples)
        with self.assertRaises(ValueError):
            arm.compare(self.digest, *self.rows, mode=arm.TAIL)

    def test_one_hop_uses_distinct_running_switch_and_preserves_chat_tail(self):
        path = self.root / "30/environ"
        for extra, valid in ((b"LAMP_VOICE_ONE_HOP=on\0", True),
                             (b"LAMP_SECOND_CHAT_HTTP_TAIL=on\0", False),
                             (b"LAMP_VOICE_ONE_HOP=on\0LAMP_SECOND_CHAT_HTTP_TAIL=on\0", False)):
            path.write_bytes(self.flags + extra)
            samples = [self.observe(pid, at, mode=arm.ONE_HOP)
                       for pid, at in ((20, 1), (20, 3), (30, 5), (30, 7))]
            if valid:
                self.assertEqual(arm.compare(self.digest, *samples, mode=arm.ONE_HOP)["simple_call"], "on")
                with self.assertRaises(ValueError):
                    arm.compare(self.digest, *samples, mode=arm.TAIL)
            else:
                with self.assertRaises(ValueError):
                    arm.compare(self.digest, *samples, mode=arm.ONE_HOP)

    def test_changed_process_during_a_read_and_duplicate_input_fail(self):
        with self.assertRaises(ValueError):
            self.observe(20, 1, (30, f"{30:032x}"))
        with self.assertRaises(ValueError):
            arm.settings(self.flags + b"LAMP_SIMPLE_CALL=off\0", b"voice\0")

    def test_wrong_binary_changed_config_unsupported_arm_and_overlaps_fail(self):
        for idx, key, value in (
            (0, "voice_sha256", "a" * 64),
            (1, "invocation", "e" * 32),
            (2, "other_config_sha256", "f" * 64),
            (0, "device", "other"),
            (1, "begin_ns", 100),
            (3, "begin_ns", 502),
        ):
            with self.subTest(key=key), self.assertRaises(ValueError):
                rows = copy.deepcopy(self.rows)
                rows[idx][key] = value
                arm.compare(self.digest, *rows)
        for flag, value in (
            (arm.MODE, "on"),
            ("LAMP_SIMPLE_CALL", "off"),
            ("LAMP_SECOND_PREPARED", "unset"),
        ):
            with self.subTest(flag=flag), self.assertRaises(ValueError):
                rows = copy.deepcopy(self.rows)
                for r in rows[2:]:
                    r["flags"][flag] = value
                arm.compare(self.digest, *rows)
        rows = [
            self.observe(20, 1),
            self.observe(20, 5),
            self.observe(30, 3),
            self.observe(30, 7),
        ]
        with self.assertRaises(ValueError):
            arm.compare(self.digest, *rows)

    def test_reboot_and_reused_invocation_between_arms_fail(self):
        for key, value in (
            ("system_boot", "12345678-aaaa-bbbb-cccc-123456789abc"),
            ("invocation", self.rows[0]["invocation"]),
        ):
            with self.subTest(key=key), self.assertRaises(ValueError):
                rows = copy.deepcopy(self.rows)
                for sample in rows[2:]:
                    sample[key] = value
                arm.compare(self.digest, *rows)

    def test_the_per_start_sessions_folder_leaves_the_hash_unchanged(self):
        """12 Dec: the unit starts the voice with .../voice/sessions/${INVOCATION_ID},
        new at every start, so the hash cuts that one argument to its folder."""
        def argv(folder):
            return (b"/opt/lampOS/voice/current/lamp-voice\0serve\0/etc/lampOS/voice/provider.json\0"
                    + folder + b"\0--microphone\0mic2\0")
        one = b"/var/lib/lampOS/voice/sessions/" + b"a" * 32
        two = b"/var/lib/lampOS/voice/sessions/" + b"0123456789abcdef" * 2
        _, base = arm.settings(self.flags, argv(one))
        self.assertEqual(base, arm.settings(self.flags, argv(two))[1])
        for other in (b"/var/lib/lampOS/voice/other/" + b"a" * 32,
                      b"/var/lib/lampOS/voice/sessions/" + b"a" * 31,
                      b"/var/lib/lampOS/voice/sessions/fixed"):
            with self.subTest(other=other):
                self.assertNotEqual(base, arm.settings(self.flags, argv(other))[1])
        self.assertNotEqual(base, arm.settings(self.flags, argv(one).replace(b"mic2", b"mic1"))[1])

    def test_hash_changes_with_other_settings_and_arguments(self):
        _, base = arm.settings(self.flags, b"voice\0")
        for env, argv in (
            (self.flags.replace(b"PRIVATE", b"CHANGED"), b"voice\0"),
            (self.flags, b"voice.other\0"),
        ):
            self.assertNotEqual(base, arm.settings(env, argv)[1])
        self.assertEqual(
            base,
            arm.settings(self.flags + b"LAMP_SECOND_PAUSE_CHAT=end\0", b"voice\0")[1],
        )


if __name__ == "__main__":
    unittest.main()
