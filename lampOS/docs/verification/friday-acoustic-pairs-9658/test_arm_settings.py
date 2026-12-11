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
        for pid, mode in (
            (20, b""),
            (30, b"LAMP_SECOND_PAUSE_CHAT=end\0LAMP_SECOND_CHAT_HTTP_TAIL=on\0"),
            (
                40,
                b"LAMP_SECOND_PAUSE_CHAT=on\0LAMP_SECOND_CHAT_HTTP_TAIL=on\0"
                b"LAMP_SECOND_EARLY_FINALIZE=on\0",
            ),
        ):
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

    def observe(self, pid, at, replacement=None):
        before = (pid, f"{pid:032x}")
        after = before if replacement is None else replacement
        with (
            patch.object(arm.socket, "gethostname", return_value="lamp-dbda.local"),
            patch.object(arm, "service", side_effect=[before, after]),
            patch.object(arm.time, "time_ns", side_effect=[at * 100, at * 100 + 5]),
        ):
            return arm.snapshot(self.root)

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


    def test_three_arms_bind_reuse_and_pause_settings(self):
        pause = [self.observe(40, 9), self.observe(40, 11)]
        arms = {"off": tuple(self.rows[:2]), "end": tuple(self.rows[2:]), "pause": tuple(pause)}
        result = arm.compare_arms(self.digest, arms)
        self.assertEqual(result["early_finalize"], "unset")
        self.assertIn("pause_bracket_ns", result)
        self.assertEqual(self.rows[2]["flags"][arm.TAIL], "on")
        for label, flag, value in (
            ("end", arm.TAIL, "unset"),
            ("end", arm.EARLY, "on"),
            ("pause", arm.EARLY, "unset"),
            ("pause", arm.TAIL, "unset"),
            ("pause", arm.MODE, "end"),
            ("off", arm.TAIL, "on"),
        ):
            with self.subTest(label=label, flag=flag), self.assertRaises(ValueError):
                bad = copy.deepcopy(arms)
                for r in bad[label]:
                    r["flags"][flag] = value
                arm.compare_arms(self.digest, bad)
        with self.assertRaises(ValueError):
            arm.compare_arms(self.digest, {"off": arms["off"], "pause": arms["pause"]})
        overlap = copy.deepcopy(arms)
        overlap["pause"][0]["begin_ns"] = 600
        with self.assertRaises(ValueError):
            arm.compare_arms(self.digest, overlap)

    def test_the_per_start_sessions_folder_leaves_the_hash_unchanged(self):
        """11 Dec: the unit starts the voice with .../voice/sessions/${INVOCATION_ID},
        new at every start, so the hash cut that one argument to its folder."""
        def argv(folder):
            return (b"/opt/lampOS/voice/current/lamp-voice\0serve\0/etc/lampOS/voice/provider.json\0"
                    + folder + b"\0--microphone\0mic2\0")
        one = b"/var/lib/lampOS/voice/sessions/" + b"a" * 32
        two = b"/var/lib/lampOS/voice/sessions/" + b"0123456789abcdef" * 2
        _, base = arm.settings(self.flags, argv(one))
        self.assertEqual(base, arm.settings(self.flags, argv(two))[1])
        for other in (
            b"/var/lib/lampOS/voice/other/" + b"a" * 32,   # another folder
            b"/var/lib/lampOS/voice/sessions/" + b"a" * 31,  # not an invocation id
            b"/var/lib/lampOS/voice/sessions/fixed",          # a fixed name
        ):
            with self.subTest(other=other):
                self.assertNotEqual(base, arm.settings(self.flags, argv(other))[1])
        self.assertNotEqual(
            base, arm.settings(self.flags, argv(one).replace(b"mic2", b"mic1"))[1]
        )

    def test_arm_switches_leave_the_other_settings_hash_unchanged(self):
        _, base = arm.settings(self.flags, b"voice\0")
        for extra in (
            b"LAMP_SECOND_CHAT_HTTP_TAIL=on\0",
            b"LAMP_SECOND_EARLY_FINALIZE=on\0LAMP_SECOND_PAUSE_CHAT=on\0",
        ):
            self.assertEqual(base, arm.settings(self.flags + extra, b"voice\0")[1])


if __name__ == "__main__":
    unittest.main()
